use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub fn list_input_devices() -> Result<Vec<String>> {
    let host = cpal::default_host();
    let devices = host
        .input_devices()
        .context("failed to enumerate input devices")?;
    let mut names = Vec::new();
    for device in devices {
        let name = device.name().unwrap_or_else(|_| "<unknown>".to_string());
        names.push(name);
    }
    Ok(names)
}

pub fn record_wav(seconds: u64, output: &Path) -> Result<(u32, u16, usize)> {
    if seconds == 0 {
        return Err(anyhow!("seconds must be greater than zero"));
    }
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| anyhow!("no default input device available"))?;
    let supported = device
        .default_input_config()
        .context("failed to get default input config")?;
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let sample_rate = config.sample_rate.0;
    let channels = config.channels;

    let samples: Arc<Mutex<Vec<i16>>> = Arc::new(Mutex::new(Vec::new()));
    let err_fn = |err| eprintln!("audio stream error: {err}");

    let stream = match sample_format {
        SampleFormat::F32 => {
            let sink = samples.clone();
            device.build_input_stream(
                &config,
                move |data: &[f32], _| {
                    let converted: Vec<i16> = data
                        .iter()
                        .map(|&sample| (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
                        .collect();
                    sink.lock().unwrap().extend(converted);
                },
                err_fn,
                None,
            )?
        }
        SampleFormat::I16 => {
            let sink = samples.clone();
            device.build_input_stream(
                &config,
                move |data: &[i16], _| {
                    sink.lock().unwrap().extend_from_slice(data);
                },
                err_fn,
                None,
            )?
        }
        SampleFormat::U16 => {
            let sink = samples.clone();
            device.build_input_stream(
                &config,
                move |data: &[u16], _| {
                    let converted: Vec<i16> = data
                        .iter()
                        .map(|&sample| (sample as i32 - 32_768) as i16)
                        .collect();
                    sink.lock().unwrap().extend(converted);
                },
                err_fn,
                None,
            )?
        }
        other => {
            return Err(anyhow!(
                "unsupported input sample format {other:?}; supported: f32, i16, u16"
            ))
        }
    };

    stream.play().context("failed to start recording")?;
    std::thread::sleep(Duration::from_secs(seconds));
    drop(stream);

    let samples = samples.lock().unwrap().clone();
    let bytes = wav_bytes(sample_rate, channels, &samples);
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(output, &bytes)
        .with_context(|| format!("failed to write {}", output.display()))?;
    Ok((sample_rate, channels, samples.len()))
}

pub fn wav_bytes(sample_rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
    let channels = channels.max(1);
    let data_len = (samples.len() * 2) as u32;
    let byte_rate = sample_rate * channels as u32 * 2;
    let block_align = channels * 2;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_wav_header() {
        let samples = vec![1i16, -1, 2, -2];
        let wav = wav_bytes(16_000, 1, &samples);
        assert_eq!(wav.len(), 44 + samples.len() * 2);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 36 + 8);
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 8);
    }

    #[test]
    fn stereo_sample_count_does_not_panic() {
        let wav = wav_bytes(44_100, 2, &[0, 0, 0, 0]);
        assert_eq!(wav.len(), 44 + 8);
    }
}
