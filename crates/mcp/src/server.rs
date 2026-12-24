use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use clockworkdsp_analysis::{Analysis, analyze, compare, spectrogram_png};
use clockworkdsp_engine::AudioBuffer;
use clockworkdsp_script::BLOCKS;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::transport::io::stdio;
use rmcp::{ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::Semaphore;

use crate::store::Store;
use crate::{ENGINE_VERSION, Folders, Pipeline, ToolError, wav};

const MAX_ATTACHED_SECONDS: f64 = 20.0;
/// Tool calls that may work at the same time.
const MAX_PARALLEL: usize = 4;

const INSTRUCTIONS: &str = "\
ClockWorkDSP kısa JavaScript kodlarından ses üretir. Döngü: render_sound ile üret, ölçümleri hedefle \
karşılaştır, kodu düzelt, aynı seed ile yeniden üret, compare_sounds ile değişikliği doğrula, \
export_sound ile kaydet. Blokları ve sınırlarını list_blocks verir. Örnek:
const pitch = env([[0, 2400], [0.35, 180]], { curve: \"exp\" })
const amp = env([[0, 0], [0.005, 1], [0.35, 0]])
const laser = osc({ shape: \"saw\", freq: pitch, duration: 0.35 }).filter({ type: \"lowpass\", freq: 6000 }).gain(amp)
export default scene([at(0, laser)])
Ölçümler sesin nasıl duyulduğunu kanıtlamaz; son kararı dinleyen insan verir.";

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ListBlocks {
    /// Yalnızca bu bloğu göster (ör. "osc"). Verilmezse hepsi listelenir.
    name: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RenderSound {
    /// `export default scene([...])` ile biten JavaScript kodu.
    code: String,
    /// Rastgelelik tohumu. Aynı kod ve tohum birebir aynı sesi verir.
    #[serde(default)]
    seed: u32,
    /// WAV verisini yanıta ekle (en fazla 20 saniyelik sesler).
    #[serde(default)]
    include_audio: bool,
    /// Spektrogram görselini yanıta ekle.
    #[serde(default = "yes")]
    include_spectrogram: bool,
}

/// Tam olarak biri verilmeli.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SoundSource {
    /// render_sound tarafından döndürülen kimlik.
    render_id: Option<String>,
    /// Çıktı veya okuma klasörüne göre WAV dosyası yolu.
    path: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AnalyzeSound {
    source: SoundSource,
    /// Spektrogram görselini yanıta ekle.
    #[serde(default = "yes")]
    include_spectrogram: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CompareSounds {
    /// Karşılaştırmanın başlangıcı, genellikle eski ses.
    a: SoundSource,
    /// Yeni ses.
    b: SoundSource,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ExportSound {
    render_id: String,
    /// Uzantısız ad. Alt klasör olabilir (ör. "laser/v2").
    name: String,
    /// Aynı adlı dosyaların üzerine yaz.
    #[serde(default)]
    overwrite: bool,
}

fn yes() -> bool {
    true
}

type ToolResult = Result<CallToolResult, ToolError>;

struct Shared {
    pipeline: Pipeline,
    folders: Folders,
    store: Mutex<Store>,
}

#[derive(Clone)]
struct Server {
    shared: Arc<Shared>,
    permits: Arc<Semaphore>,
}

fn structured(value: &impl Serialize) -> ToolResult {
    let value = serde_json::to_value(value).map_err(ToolError::internal)?;
    Ok(CallToolResult::structured(value))
}

fn failure(error: &ToolError) -> CallToolResult {
    CallToolResult::structured_error(json!(error))
}

fn attach_spectrogram(result: &mut CallToolResult, audio: &AudioBuffer) -> Result<(), ToolError> {
    let png = spectrogram_png(audio).map_err(ToolError::internal)?;
    let data = BASE64_STANDARD.encode(png);
    result.content.push(ContentBlock::image(data, "image/png"));
    Ok(())
}

impl Shared {
    fn store(&self) -> std::sync::MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn rendered(&self, render_id: &str) -> Result<Arc<crate::Rendered>, ToolError> {
        self.store().get(render_id).ok_or_else(|| {
            let shown: String = render_id.chars().take(40).collect();
            ToolError::new("render_not_found", format!("{shown} bellekte yok"))
                .hint("Aynı kodu ve tohumu render_sound ile yeniden üretin; kimlik aynı kalır.")
        })
    }

    fn load(&self, source: &SoundSource) -> Result<(AudioBuffer, Analysis), ToolError> {
        match (&source.render_id, &source.path) {
            (Some(id), None) => {
                let sound = self.rendered(id)?;
                Ok((sound.audio.clone(), sound.analysis.clone()))
            }
            (None, Some(path)) => {
                let audio = wav::read(&self.folders.resolve(path)?)?;
                let analysis = analyze(&audio);
                Ok((audio, analysis))
            }
            _ => Err(ToolError::new(
                "invalid_parameter",
                "render_id veya path alanlarından tam olarak biri verilmeli",
            )),
        }
    }

    fn render(&self, request: &RenderSound) -> ToolResult {
        let sound = Arc::new(self.pipeline.render(&request.code, request.seed)?);
        self.store().insert(sound.clone());
        let mut view = sound.result();
        let attach = request.include_audio && sound.analysis.duration_s <= MAX_ATTACHED_SECONDS;
        if request.include_audio && !attach {
            view.render.warnings.push(format!(
                "Ses {MAX_ATTACHED_SECONDS} saniyeden uzun olduğu için yanıta eklenmedi; export_sound kullanın."
            ));
        }
        let mut result = structured(&view)?;
        if request.include_spectrogram {
            attach_spectrogram(&mut result, &sound.audio)?;
        }
        if attach {
            let data = BASE64_STANDARD.encode(wav::encode(&sound.audio)?);
            result.content.push(ContentBlock::audio(data, "audio/wav"));
        }
        Ok(result)
    }

    fn export(&self, request: &ExportSound) -> ToolResult {
        let sound = self.rendered(&request.render_id)?;
        let wav = wav::encode(&sound.audio)?;
        let code = sound.annotated_code();
        let paths = self.folders.write(
            &request.name,
            request.overwrite,
            &[("wav", &wav), ("js", code.as_bytes())],
        )?;
        structured(&json!({
            "render_id": sound.render_id,
            "seed": sound.seed,
            "wav_path": paths[0],
            "js_path": paths[1],
        }))
    }
}

impl Server {
    /// Runs slow work off the protocol thread. A panic becomes a tool error.
    async fn run(
        &self,
        work: impl FnOnce(&Shared) -> ToolResult + Send + 'static,
    ) -> CallToolResult {
        let shared = self.shared.clone();
        let permit = self.permits.clone().acquire_owned().await;
        let task = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work(&shared)
        });
        match task.await {
            Ok(Ok(result)) => result,
            Ok(Err(error)) => failure(&error),
            Err(error) => failure(&ToolError::internal(error)),
        }
    }
}

#[tool_router]
impl Server {
    #[tool(
        description = "Ses dilinin bloklarını; parametreleri, birimleri, varsayılanları, sınırları ve çalışan örnekleriyle listeler.",
        annotations(read_only_hint = true)
    )]
    async fn list_blocks(&self, Parameters(request): Parameters<ListBlocks>) -> CallToolResult {
        let blocks: Vec<_> = BLOCKS
            .iter()
            .filter(|b| request.name.as_deref().is_none_or(|name| name == b.name))
            .collect();
        if blocks.is_empty() {
            let names: Vec<&str> = BLOCKS.iter().map(|b| b.name).collect();
            let error = ToolError::new("invalid_parameter", "Bu adda bir blok yok")
                .hint(format!("Bloklar: {}.", names.join(", ")));
            return failure(&error);
        }
        structured(&json!({ "blocks": blocks })).unwrap_or_else(|e| failure(&e))
    }

    #[tool(
        description = "JavaScript ses kodunu çalıştırır. render_id, ölçümler, Türkçe özet ve spektrogram döner. Hata olursa satır numarası ve düzeltme ipucu verir.",
        annotations(read_only_hint = true)
    )]
    async fn render_sound(&self, Parameters(request): Parameters<RenderSound>) -> CallToolResult {
        self.run(move |shared| shared.render(&request)).await
    }

    #[tool(
        description = "Üretilmiş bir sesi veya izin verilen klasördeki bir WAV dosyasını ölçer.",
        annotations(read_only_hint = true)
    )]
    async fn analyze_sound(&self, Parameters(request): Parameters<AnalyzeSound>) -> CallToolResult {
        self.run(move |shared| {
            let (audio, analysis) = shared.load(&request.source)?;
            let mut result = structured(&json!({ "analysis": analysis }))?;
            if request.include_spectrogram {
                attach_spectrogram(&mut result, &audio)?;
            }
            Ok(result)
        })
        .await
    }

    #[tool(
        description = "İki sesi ölçüm ölçüm karşılaştırır; farkları sayıyla ve cümleyle anlatır.",
        annotations(read_only_hint = true)
    )]
    async fn compare_sounds(
        &self,
        Parameters(request): Parameters<CompareSounds>,
    ) -> CallToolResult {
        self.run(move |shared| {
            let a = shared.load(&request.a)?;
            let b = shared.load(&request.b)?;
            structured(&compare((&a.0, &a.1), (&b.0, &b.1)))
        })
        .await
    }

    #[tool(
        description = "Üretilmiş sesi WAV olarak ve onu üreten JavaScript koduyla birlikte çıktı klasörüne yazar.",
        annotations(read_only_hint = false, destructive_hint = true)
    )]
    async fn export_sound(&self, Parameters(request): Parameters<ExportSound>) -> CallToolResult {
        self.run(move |shared| shared.export(&request)).await
    }
}

#[tool_handler]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        let mut config = ServerConfig::new(ServerCapabilities::builder().enable_tools().build());
        config.server_info = Implementation::new("clockworkdsp", ENGINE_VERSION);
        config.instructions = Some(INSTRUCTIONS.to_owned());
        config
    }
}

/// Serves MCP on stdin and stdout until the client disconnects.
pub fn serve_stdio(pipeline: Pipeline, folders: Folders) -> io::Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    let server = Server {
        shared: Arc::new(Shared {
            pipeline,
            folders,
            store: Mutex::default(),
        }),
        permits: Arc::new(Semaphore::new(MAX_PARALLEL)),
    };
    let result = runtime.block_on(async {
        let service = server.serve(stdio()).await.map_err(io::Error::other)?;
        service.waiting().await.map_err(io::Error::other)
    });
    // Do not wait for unfinished renders; their workers exit with us.
    runtime.shutdown_background();
    result.map(|_| ())
}
