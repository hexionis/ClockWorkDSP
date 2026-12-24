#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use clockworkdsp_mcp::{
    Folders, Limits, Pipeline, ToolError, WorkerCommand, run_worker, serve_stdio, wav,
};
use serde_json::{Value, json};

const DEFAULT_OUTPUT: &str = "clockworkdsp-output";

/// Yapay zekânın kod yazarak kullandığı ses motoru.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Bir JavaScript dosyasını WAV ve spektrogram olarak üretir, ölçümleri yazar.
    Render {
        file: PathBuf,
        /// Rastgelelik tohumu.
        #[arg(long, default_value_t = 0)]
        seed: u32,
        /// Dosyaların yazılacağı klasör.
        #[arg(long, default_value = DEFAULT_OUTPUT)]
        output_dir: PathBuf,
        /// Uzantısız çıktı adı. Verilmezse JavaScript dosyasının adı kullanılır.
        #[arg(long)]
        name: Option<String>,
        /// Var olan dosyaların üzerine yazar.
        #[arg(long)]
        overwrite: bool,
        #[command(flatten)]
        limits: LimitArgs,
    },
    /// Bir WAV dosyasını ölçer.
    Analyze { file: PathBuf },
    /// MCP sunucusunu stdin ve stdout üzerinden çalıştırır.
    Mcp {
        /// export_sound'un yazabildiği tek klasör.
        #[arg(long, default_value = DEFAULT_OUTPUT)]
        output_dir: PathBuf,
        /// analyze_sound ve compare_sounds'un ayrıca okuyabildiği klasör.
        #[arg(long)]
        input_dir: Option<PathBuf>,
        #[command(flatten)]
        limits: LimitArgs,
    },
    /// Used internally: runs one script in its own process.
    #[command(hide = true)]
    Worker,
}

fn seconds(text: &str) -> Result<f64, String> {
    text.parse::<f64>()
        .ok()
        .filter(|v| (0.001..=86_400.0).contains(v))
        .ok_or_else(|| "0.001 ile 86400 arasında bir sayı olmalı".to_owned())
}

/// Güvenlik sınırları.
#[derive(Debug, Args)]
struct LimitArgs {
    #[arg(long, value_parser = seconds, default_value_t = Limits::default().script_seconds)]
    max_script_seconds: f64,
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=4096), default_value_t = Limits::default().script_memory_mb)]
    max_script_memory_mb: u32,
    #[arg(long, value_parser = clap::value_parser!(u32).range(64..=768), default_value_t = Limits::default().stack_kb)]
    max_stack_kb: u32,
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=65_536), default_value_t = Limits::default().code_kb)]
    max_code_kb: u32,
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=10_000_000), default_value_t = Limits::default().nodes)]
    max_nodes: u32,
    #[arg(long, value_parser = seconds, default_value_t = Limits::default().audio_seconds)]
    max_audio_seconds: f64,
    #[arg(long, value_parser = seconds, default_value_t = Limits::default().render_seconds)]
    max_render_seconds: f64,
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=65_536), default_value_t = Limits::default().render_memory_mb)]
    max_render_memory_mb: u32,
}

impl From<LimitArgs> for Limits {
    fn from(args: LimitArgs) -> Self {
        Self {
            script_seconds: args.max_script_seconds,
            script_memory_mb: args.max_script_memory_mb,
            stack_kb: args.max_stack_kb,
            code_kb: args.max_code_kb,
            nodes: args.max_nodes,
            audio_seconds: args.max_audio_seconds,
            render_seconds: args.max_render_seconds,
            render_memory_mb: args.max_render_memory_mb,
        }
    }
}

fn pipeline(limits: LimitArgs) -> io::Result<Pipeline> {
    Ok(Pipeline {
        worker: WorkerCommand {
            program: std::env::current_exe()?,
            args: vec!["worker".to_owned()],
        },
        limits: limits.into(),
    })
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Worker => run_worker(),
        Command::Mcp {
            output_dir,
            input_dir,
            limits,
        } => pipeline(limits).and_then(|pipeline| {
            let folders = Folders {
                output: output_dir,
                input: input_dir,
            };
            serve_stdio(pipeline, folders)
        }),
        Command::Analyze { file } => return report(analyze(&file)),
        Command::Render {
            file,
            seed,
            output_dir,
            name,
            overwrite,
            limits,
        } => match pipeline(limits) {
            Err(e) => Err(e),
            Ok(pipeline) => {
                let folders = Folders {
                    output: output_dir,
                    input: None,
                };
                let result = render(&pipeline, &folders, &file, seed, name, overwrite);
                return report(result);
            }
        },
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("clockworkdsp: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Prints the result or the error as JSON on stdout.
fn report(result: Result<Value, ToolError>) -> ExitCode {
    let (value, code) = match result {
        Ok(value) => (value, ExitCode::SUCCESS),
        Err(error) => (json!(error), ExitCode::FAILURE),
    };
    match writeln!(io::stdout(), "{value:#}") {
        Ok(()) => code,
        Err(_) => ExitCode::FAILURE,
    }
}

fn analyze(file: &Path) -> Result<Value, ToolError> {
    let audio = wav::read(file)?;
    Ok(json!({ "analysis": clockworkdsp_mcp::analyze(&audio) }))
}

fn render(
    pipeline: &Pipeline,
    folders: &Folders,
    file: &Path,
    seed: u32,
    name: Option<String>,
    overwrite: bool,
) -> Result<Value, ToolError> {
    let code = std::fs::read_to_string(file)
        .map_err(|e| ToolError::new("io_error", format!("{} okunamadı: {e}", file.display())))?;
    let name = name
        .or_else(|| Some(file.file_stem()?.to_str()?.to_owned()))
        .unwrap_or_default();
    let sound = pipeline.render(&code, seed)?;
    let wav = wav::encode(&sound.audio)?;
    let png = clockworkdsp_mcp::spectrogram_png(&sound.audio).map_err(ToolError::internal)?;
    let paths = folders.write(&name, overwrite, &[("wav", &wav), ("png", &png)])?;
    let mut value = json!(sound.result());
    value["files"] = json!({ "wav": paths[0], "spectrogram": paths[1] });
    Ok(value)
}
