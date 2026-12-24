//! WAV reading and writing. Headers of files that are read are not trusted.

use std::fs;
use std::io::Cursor;
use std::panic::catch_unwind;
use std::path::Path;

use clockworkdsp_engine::AudioBuffer;
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};

use crate::ToolError;

const MAX_BYTES: u64 = 200 * 1024 * 1024;
const MAX_SECONDS: u32 = 120;

/// Encodes 24 bit PCM without dither, so equal sounds give equal bytes.
pub fn encode(audio: &AudioBuffer) -> Result<Vec<u8>, ToolError> {
    let spec = WavSpec {
        channels: audio.channels.len() as u16,
        sample_rate: audio.sample_rate,
        bits_per_sample: 24,
        sample_format: SampleFormat::Int,
    };
    let mut bytes = Cursor::new(Vec::new());
    let mut writer = WavWriter::new(&mut bytes, spec).map_err(ToolError::internal)?;
    for frame in 0..audio.frames() {
        for channel in &audio.channels {
            let value = (f64::from(channel[frame].clamp(-1.0, 1.0)) * 8_388_607.0).round();
            writer
                .write_sample(value as i32)
                .map_err(ToolError::internal)?;
        }
    }
    writer.finalize().map_err(ToolError::internal)?;
    Ok(bytes.into_inner())
}

fn invalid(message: impl Into<String>) -> ToolError {
    ToolError::new("invalid_audio_file", message)
}

/// Reads a 16, 24 or 32 bit WAV file with one or two channels.
pub fn read(path: &Path) -> Result<AudioBuffer, ToolError> {
    let metadata =
        fs::metadata(path).map_err(|e| invalid(format!("Ses dosyası açılamadı: {e}")))?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return Err(invalid(format!(
            "Ses dosyası en fazla {} MB büyüklüğünde bir WAV dosyası olmalı",
            MAX_BYTES / (1024 * 1024)
        )));
    }
    let bytes = fs::read(path).map_err(|e| invalid(format!("Ses dosyası okunamadı: {e}")))?;
    // A malformed file must not take the server down if the decoder panics.
    catch_unwind(|| decode(&bytes)).unwrap_or_else(|_| Err(invalid("WAV dosyası bozuk")))
}

fn decode(bytes: &[u8]) -> Result<AudioBuffer, ToolError> {
    let broken = |e: hound::Error| invalid(format!("WAV dosyası çözülemedi: {e}"));
    let mut reader = WavReader::new(Cursor::new(bytes)).map_err(broken)?;
    let spec = reader.spec();
    let supported = match spec.sample_format {
        SampleFormat::Int => matches!(spec.bits_per_sample, 16 | 24 | 32),
        SampleFormat::Float => spec.bits_per_sample == 32,
    };
    if !supported
        || !(1..=2).contains(&spec.channels)
        || !(8_000..=192_000).contains(&spec.sample_rate)
    {
        return Err(invalid(format!(
            "Desteklenmeyen WAV: {} kanal, {} Hz, {} bit",
            spec.channels, spec.sample_rate, spec.bits_per_sample
        ))
        .hint("16, 24, 32 bit PCM veya 32 bit float; 1 veya 2 kanal; 8 - 192 kHz desteklenir."));
    }
    if reader.duration() > MAX_SECONDS * spec.sample_rate {
        return Err(invalid(format!(
            "Ses dosyası en fazla {MAX_SECONDS} saniye olabilir"
        )));
    }
    let samples: Vec<f32> = match spec.sample_format {
        SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>(),
        SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f64;
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| (f64::from(v) * scale) as f32))
                .collect()
        }
    }
    .map_err(broken)?;
    let count = usize::from(spec.channels);
    let channels = (0..count)
        .map(|c| samples.iter().skip(c).step_by(count).copied().collect())
        .collect();
    Ok(AudioBuffer {
        sample_rate: spec.sample_rate,
        channels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip() {
        let audio = AudioBuffer::mono(48_000, vec![0.0, 0.5, -0.25, 1.0, -1.0]);
        let decoded = decode(&encode(&audio).unwrap()).unwrap();
        for (a, b) in audio.channels[0].iter().zip(&decoded.channels[0]) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn broken_files_are_errors() {
        let good = encode(&AudioBuffer::mono(48_000, vec![0.5; 1000])).unwrap();
        assert!(decode(b"").is_err());
        assert!(decode(b"RIFF\xff\xff\xff\xffWAVEfmt ").is_err());
        assert!(decode(&good[..good.len() / 2]).is_err());
        // A header that promises far more audio than allowed.
        let mut huge = good.clone();
        let data = huge.windows(4).position(|w| w == b"data").unwrap() + 4;
        huge[data..data + 4].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        assert!(decode(&huge).is_err());
    }
}
