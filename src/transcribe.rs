use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::path::Path;

pub const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";
pub const DEFAULT_TRANSCRIBE_MODEL: &str = "whisper-1";
pub const WAV_CONTENT_TYPE: &str = "audio/wav";
pub const RESPONSE_FORMAT: &str = "json";
const MAX_ERROR_SNIPPET_CHARS: usize = 500;

/// Returns `true` when the bytes start with a RIFF/WAVE header.
pub fn has_wav_header(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE"
}

/// Validate that non-empty WAV bytes carry a RIFF/WAVE header.
pub fn validate_wav_bytes(bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() {
        bail!("WAV file is empty");
    }
    if !has_wav_header(bytes) {
        bail!("invalid WAV header: expected RIFF/WAVE signature");
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscriptionRequest {
    pub url: String,
    pub model: String,
    pub response_format: &'static str,
    pub filename: String,
    pub content_type: &'static str,
}

/// Build the non-secret metadata for a transcription multipart request.
pub fn build_transcription_request(
    base_url: &str,
    model: &str,
    path: &Path,
) -> TranscriptionRequest {
    let model = model.trim();
    let model = if model.is_empty() {
        DEFAULT_TRANSCRIBE_MODEL.to_string()
    } else {
        model.to_string()
    };
    let filename = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "audio.wav".to_string());
    TranscriptionRequest {
        url: format!("{}/audio/transcriptions", base_url.trim_end_matches('/')),
        model,
        response_format: RESPONSE_FORMAT,
        filename,
        content_type: WAV_CONTENT_TYPE,
    }
}

/// Extract the transcript from a JSON response body.
pub fn extract_transcript(value: &Value) -> Result<String> {
    value
        .get("text")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| anyhow!("transcription response did not contain a text field"))
}

/// Parse an HTTP status and response body from the transcription endpoint.
pub fn parse_transcription_response(status: u16, body: &str) -> Result<String> {
    if !(200..=299).contains(&status) {
        let snippet: String = body.chars().take(MAX_ERROR_SNIPPET_CHARS).collect();
        bail!("transcription error {status}: {snippet}");
    }
    let value: Value = serde_json::from_str(body).context("invalid transcription JSON")?;
    extract_transcript(&value)
}

/// Transcribe a WAV file with an OpenAI-compatible `/audio/transcriptions` endpoint.
pub async fn transcribe_audio(path: &Path) -> Result<String> {
    let audio = std::fs::read(path)
        .with_context(|| format!("failed to read WAV file {}", path.display()))?;
    validate_wav_bytes(&audio)?;

    let api_key =
        env_non_empty("OPENAI_API_KEY").ok_or_else(|| anyhow!("OPENAI_API_KEY is not set"))?;
    let base_url = env_non_empty("OPENAI_BASE_URL").unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
    let model = env_non_empty("VOICELENS_TRANSCRIBE_MODEL")
        .unwrap_or_else(|| DEFAULT_TRANSCRIBE_MODEL.to_string());
    let request = build_transcription_request(&base_url, &model, path);

    let file_part = reqwest::multipart::Part::bytes(audio)
        .file_name(request.filename.clone())
        .mime_str(request.content_type)
        .context("failed to set WAV content type")?;
    let form = reqwest::multipart::Form::new()
        .part("file", file_part)
        .text("model", request.model.clone())
        .text("response_format", request.response_format);

    let client = reqwest::Client::builder()
        .user_agent(concat!("voicelens/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .context("failed to build HTTP client")?;
    let response = client
        .post(&request.url)
        .bearer_auth(api_key)
        .multipart(form)
        .send()
        .await
        .with_context(|| format!("request to {} failed", request.url))?;
    let status = response.status().as_u16();
    let body = response.text().await.unwrap_or_default();
    parse_transcription_response(status, &body)
}

fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::wav_bytes;
    use serde_json::json;
    use std::path::Path;

    #[test]
    fn validates_riff_wave_header() {
        let wav = wav_bytes(16_000, 1, &[1, -1, 2, -2]);
        assert!(has_wav_header(&wav));
        assert!(validate_wav_bytes(&wav).is_ok());

        assert!(!has_wav_header(&wav[..11]));
        assert!(validate_wav_bytes(&wav[..11]).is_err());
        assert!(validate_wav_bytes(b"").is_err());

        let mut not_wave = wav.clone();
        not_wave[8..12].copy_from_slice(b"AVI ");
        assert!(!has_wav_header(&not_wave));
        assert!(validate_wav_bytes(&not_wave).is_err());
    }

    #[test]
    fn builds_transcription_request_metadata() {
        let request = build_transcription_request(
            "https://api.example.com/v1/",
            "whisper-1",
            Path::new("dir/voice.wav"),
        );
        assert_eq!(
            request.url,
            "https://api.example.com/v1/audio/transcriptions"
        );
        assert_eq!(request.model, "whisper-1");
        assert_eq!(request.response_format, "json");
        assert_eq!(request.filename, "voice.wav");
        assert_eq!(request.content_type, "audio/wav");
    }

    #[test]
    fn falls_back_to_default_transcription_model() {
        let request = build_transcription_request(DEFAULT_BASE_URL, "  ", Path::new("clip.wav"));
        assert_eq!(request.model, DEFAULT_TRANSCRIBE_MODEL);
        assert_eq!(
            request.url,
            "https://api.openai.com/v1/audio/transcriptions"
        );
        assert_eq!(request.filename, "clip.wav");
    }

    #[test]
    fn parses_transcription_response_text() {
        assert_eq!(
            parse_transcription_response(200, r#"{"text":"open settings"}"#).unwrap(),
            "open settings"
        );
        assert_eq!(
            extract_transcript(&json!({"text": "hello"})).unwrap(),
            "hello"
        );
    }

    #[test]
    fn reports_transcription_errors_with_status_and_snippet() {
        let body = "x".repeat(600);
        let err = parse_transcription_response(401, &body)
            .unwrap_err()
            .to_string();
        assert!(err.contains("401"));
        assert!(err.contains(&"x".repeat(500)));
        assert!(!err.contains(&"x".repeat(501)));

        let err = parse_transcription_response(500, "server exploded")
            .unwrap_err()
            .to_string();
        assert!(err.contains("500"));
        assert!(err.contains("server exploded"));
    }

    #[test]
    fn rejects_malformed_or_missing_transcript() {
        assert!(parse_transcription_response(200, "not json").is_err());
        assert!(parse_transcription_response(200, r#"{"other":"value"}"#).is_err());
        assert!(extract_transcript(&json!({"text": 42})).is_err());
    }
}
