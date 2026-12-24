//! Script, render and measure. The MCP tools and the command line both go
//! through here, so the same code always gives the same sound.

use clockworkdsp_analysis::{Analysis, analyze};
use clockworkdsp_engine::{AudioBuffer, amplitude_to_db};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::worker::render_in_worker;
use crate::{ENGINE_VERSION, Limits, ToolError, WorkerCommand};

#[derive(Debug, Clone)]
pub struct Pipeline {
    pub worker: WorkerCommand,
    pub limits: Limits,
}

/// State before the output stage. `Analysis` describes the sound after it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RenderReport {
    pub pre_limit_peak_dbfs: Option<f64>,
    pub output_gain_db: f64,
    pub non_finite_samples: u64,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Rendered {
    pub render_id: String,
    pub code: String,
    pub seed: u32,
    pub audio: AudioBuffer,
    pub report: RenderReport,
    pub analysis: Analysis,
}

/// The JSON that clients see.
#[derive(Debug, Clone, Serialize)]
pub struct RenderResult<'a> {
    pub render_id: &'a str,
    pub seed: u32,
    pub engine_version: &'static str,
    pub render: RenderReport,
    pub analysis: &'a Analysis,
}

fn round2(value: f32) -> f64 {
    (f64::from(value) * 100.0).round() / 100.0 + 0.0
}

fn render_id(code: &str, seed: u32) -> String {
    let mut hash = Sha256::new();
    hash.update(ENGINE_VERSION);
    hash.update([0]);
    hash.update(seed.to_le_bytes());
    hash.update(code);
    hash.finalize()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl Pipeline {
    pub fn render(&self, code: &str, seed: u32) -> Result<Rendered, ToolError> {
        let output = render_in_worker(&self.worker, code, seed, &self.limits)?;
        let mut warnings = Vec::new();
        if output.non_finite_samples > 0 {
            warnings.push(format!(
                "{} geçersiz (NaN/Inf) örnek sessizliğe çevrildi.",
                output.non_finite_samples
            ));
        }
        if output.output_gain_db < 0.0 {
            warnings.push(format!(
                "Ses izin verilen tepeyi aştığı için {:.2} dB kısıldı.",
                -output.output_gain_db
            ));
        }
        if output.tail_truncated {
            warnings.push(format!(
                "Ses kuyruğu {} saniyede söndürülerek kesildi.",
                self.limits.audio_seconds
            ));
        }
        let peak = output.pre_limit_peak;
        Ok(Rendered {
            render_id: render_id(code, seed),
            code: code.to_owned(),
            seed,
            analysis: analyze(&output.audio),
            audio: output.audio,
            report: RenderReport {
                pre_limit_peak_dbfs: (peak > 0.0).then(|| round2(amplitude_to_db(peak))),
                output_gain_db: round2(output.output_gain_db),
                non_finite_samples: output.non_finite_samples,
                warnings,
            },
        })
    }
}

impl Rendered {
    pub fn result(&self) -> RenderResult<'_> {
        RenderResult {
            render_id: &self.render_id,
            seed: self.seed,
            engine_version: ENGINE_VERSION,
            render: self.report.clone(),
            analysis: &self.analysis,
        }
    }

    /// The script plus a note on how to reproduce the sound. The note goes
    /// last so that line numbers in errors stay the same.
    pub fn annotated_code(&self) -> String {
        format!(
            "{}\n// clockworkdsp {ENGINE_VERSION}, seed: {}\n",
            self.code.trim_end(),
            self.seed
        )
    }
}
