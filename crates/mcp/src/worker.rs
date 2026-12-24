//! Runs scripts and renders in a child process.
//!
//! QuickJS only polls its interrupt handler, so a script stuck in long native
//! calls can outlive any time limit by minutes. A process can always be
//! killed, and a crash or memory exhaustion in it cannot take the server down.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use clockworkdsp_engine::{AudioBuffer, RenderError, RenderOutput, SAMPLE_RATE, render};
use serde::{Deserialize, Serialize};

use crate::{Limits, ToolError};

/// Time to start the process, independent of the script.
const STARTUP: Duration = Duration::from_secs(10);
/// The worker enforces its limits itself; this much later it is killed.
const SCRIPT_GRACE: Duration = Duration::from_millis(500);
const RENDER_GRACE: Duration = Duration::from_secs(2);

const SCRIPT_STARTED: u8 = b'S';
const RENDER_STARTED: u8 = b'R';
const FAILED: u8 = b'E';
const REPORT: u8 = b'D';
const AUDIO: u8 = b'A';

/// How to start a worker: a program that ends up in [`run_worker`].
#[derive(Debug, Clone)]
pub struct WorkerCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Request {
    code: String,
    seed: u32,
    limits: Limits,
}

#[derive(Debug, Serialize, Deserialize)]
struct Report {
    pre_limit_peak: f32,
    output_gain_db: f32,
    non_finite_samples: u64,
    tail_truncated: bool,
}

fn write_frame(out: &mut impl Write, tag: u8, payload: &[u8]) -> io::Result<()> {
    let length = u32::try_from(payload.len()).map_err(io::Error::other)?;
    out.write_all(&[tag])?;
    out.write_all(&length.to_le_bytes())?;
    out.write_all(payload)?;
    out.flush()
}

fn read_frame(input: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
    let mut head = [0; 5];
    input.read_exact(&mut head)?;
    let length = u32::from_le_bytes([head[1], head[2], head[3], head[4]]);
    let mut payload = Vec::new();
    input.take(u64::from(length)).read_to_end(&mut payload)?;
    if payload.len() != length as usize {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok((head[0], payload))
}

/// Entry point of the child process. stdin and stdout are private pipes to
/// the parent, not the MCP connection.
pub fn run_worker() -> io::Result<()> {
    let (_, payload) = read_frame(&mut io::stdin().lock())?;
    let request: Request = serde_json::from_slice(&payload)?;
    // The parent keeps stdin open. If it dies, so does this process.
    thread::spawn(|| {
        let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
        std::process::exit(1);
    });
    let mut out = io::stdout().lock();
    write_frame(&mut out, SCRIPT_STARTED, &[])?;
    let limits = &request.limits;
    let result = clockworkdsp_script::run(&request.code, request.seed, &limits.script())
        .map_err(ToolError::from)
        .and_then(|graph| {
            write_frame(&mut out, RENDER_STARTED, &[]).map_err(ToolError::internal)?;
            render(&graph, &limits.render()).map_err(|e| render_error(&e, limits))
        });
    match result {
        Err(error) => write_frame(&mut out, FAILED, &serde_json::to_vec(&error)?),
        Ok(output) => {
            let report = Report {
                pre_limit_peak: output.pre_limit_peak,
                output_gain_db: output.output_gain_db,
                non_finite_samples: output.non_finite_samples,
                tail_truncated: output.tail_truncated,
            };
            write_frame(&mut out, REPORT, &serde_json::to_vec(&report)?)?;
            let samples = output.audio.channels.first().map_or(&[][..], Vec::as_slice);
            let bytes: Vec<u8> = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
            write_frame(&mut out, AUDIO, &bytes)
        }
    }
}

fn render_timeout(limits: &Limits) -> ToolError {
    ToolError::new(
        "render_timeout",
        format!(
            "Render {} saniyeden uzun sürdü ve durduruldu",
            limits.render_seconds
        ),
    )
    .hint("Daha kısa bir ses veya daha az blok deneyin.")
}

fn script_timeout(limits: &Limits) -> ToolError {
    ToolError::new(
        "script_timeout",
        format!(
            "Betik {} saniyeden uzun sürdü ve durduruldu",
            limits.script_seconds
        ),
    )
    .hint("Betik sesi yalnızca tarif etmeli; örnekleri döngüde hesaplamayın.")
}

fn render_error(error: &RenderError, limits: &Limits) -> ToolError {
    match error {
        RenderError::Timeout => render_timeout(limits),
        RenderError::Memory { required, .. } => ToolError::new(
            "render_memory",
            format!(
                "Render yaklaşık {} MB bellek istiyor, sınır {} MB",
                required.div_ceil(1024 * 1024),
                limits.render_memory_mb
            ),
        )
        .hint("Uzun echo süreleri ve çok sayıda blok belleği artırır."),
        RenderError::TooLong => ToolError::new(
            "duration_limit",
            format!("Ses en fazla {} saniye olabilir", limits.audio_seconds),
        ),
        RenderError::Empty => ToolError::internal(error),
    }
}

/// Kills the worker when dropped, whatever happened before.
struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Runs one script in a new worker process and waits for the result.
pub(crate) fn render_in_worker(
    command: &WorkerCommand,
    code: &str,
    seed: u32,
    limits: &Limits,
) -> Result<RenderOutput, ToolError> {
    let mut process = Command::new(&command.program);
    process
        .args(&command.args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    if let Some(root) = std::env::var_os("SystemRoot") {
        // Windows system libraries do not load without it.
        process.env("SystemRoot", root);
    }
    let mut child = Guard(process.spawn().map_err(ToolError::internal)?);
    let (Some(mut stdin), Some(mut stdout)) = (child.0.stdin.take(), child.0.stdout.take()) else {
        return Err(ToolError::internal("worker pipes are missing"));
    };

    let (sender, frames) = mpsc::channel();
    thread::spawn(move || {
        while let Ok(frame) = read_frame(&mut stdout) {
            if sender.send(frame).is_err() {
                break;
            }
        }
    });

    let request = Request {
        code: code.to_owned(),
        seed,
        limits: limits.clone(),
    };
    let payload = serde_json::to_vec(&request).map_err(ToolError::internal)?;
    write_frame(&mut stdin, b'Q', &payload).map_err(ToolError::internal)?;

    let mut patience = STARTUP;
    let mut on_timeout = ToolError::new("internal_error", "İşçi süreç zamanında başlamadı");
    let mut report: Option<Report> = None;
    loop {
        let (tag, payload) = match frames.recv_timeout(patience) {
            Ok(frame) => frame,
            Err(RecvTimeoutError::Timeout) => return Err(on_timeout),
            Err(RecvTimeoutError::Disconnected) => {
                return Err(ToolError::internal("the worker process ended unexpectedly"));
            }
        };
        match (tag, report.take()) {
            (SCRIPT_STARTED, _) => {
                patience = limits.script_time() + SCRIPT_GRACE;
                on_timeout = script_timeout(limits);
            }
            (RENDER_STARTED, _) => {
                patience = limits.render_time() + RENDER_GRACE;
                on_timeout = render_timeout(limits);
            }
            (FAILED, _) => {
                return Err(serde_json::from_slice(&payload).unwrap_or_else(ToolError::internal));
            }
            (REPORT, _) => {
                report = Some(serde_json::from_slice(&payload).map_err(ToolError::internal)?);
            }
            (AUDIO, Some(report)) => {
                let samples = payload
                    .as_chunks()
                    .0
                    .iter()
                    .map(|bytes| f32::from_le_bytes(*bytes))
                    .collect();
                return Ok(RenderOutput {
                    audio: AudioBuffer::mono(SAMPLE_RATE, samples),
                    pre_limit_peak: report.pre_limit_peak,
                    output_gain_db: report.output_gain_db,
                    non_finite_samples: report.non_finite_samples,
                    tail_truncated: report.tail_truncated,
                });
            }
            _ => return Err(ToolError::internal("unexpected frame from the worker")),
        }
    }
}
