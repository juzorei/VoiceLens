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

    let api_key = env_non_empty("OPENAI_API_KEY")
        .ok_or_else(|| anyhow!("OPENAI_API_KEY is not set"))?;
    let base_url =
        env_non_empty("OPENAI_BASE_URL").unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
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
    std::env::var(name)
        .ok()
        .filter(|value| !value.is_empty())
}
