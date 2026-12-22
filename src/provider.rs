use crate::annotations::{parse_agent_response, AgentResponse, Annotation, AnnotationKind};
use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};

pub const SCHEMA_INSTRUCTION: &str = "Return ONLY a JSON object with this exact shape: {\"answer\": string, \"annotations\": [{\"kind\": \"circle\"|\"rect\"|\"label\", \"x\": number, \"y\": number, \"w\": number, \"h\": number, \"text\": string}]}. Coordinates and sizes are normalized to 0..1 relative to the screenshot top-left. Use circle or rect to point at UI elements and label for short text. Do not wrap JSON in prose.";

pub fn mock_response(question: &str) -> AgentResponse {
    AgentResponse {
        answer: format!("Mock answer for: {question}"),
        annotations: vec![Annotation {
            kind: AnnotationKind::Rect,
            x: 0.1,
            y: 0.1,
            w: Some(0.3),
            h: Some(0.08),
            text: Some("mock annotation".into()),
        }],
    }
}

pub fn build_openai_payload(model: &str, question: &str, image_png: &[u8]) -> Value {
    let image_b64 = STANDARD.encode(image_png);
    json!({
        "model": model,
        "messages": [
            {
                "role": "system",
                "content": SCHEMA_INSTRUCTION
            },
            {
                "role": "user",
                "content": [
                    { "type": "text", "text": question },
                    {
                        "type": "image_url",
                        "image_url": { "url": format!("data:image/png;base64,{image_b64}") }
                    }
                ]
            }
        ]
    })
}

pub async fn ask(
    provider: &str,
    question: &str,
    image_png: &[u8],
    width: u32,
    height: u32,
) -> Result<AgentResponse> {
    match provider.to_ascii_lowercase().as_str() {
        "mock" => Ok(mock_response(question)),
        "openai" => ask_openai(question, image_png).await,
        other => bail!("unsupported provider {other:?}; expected mock or openai"),
    }
    .map(|mut response| {
        // Keep the dimensions in the answer if the model forgot to mention them.
        if response.answer.is_empty() {
            response.answer = format!("Screen {width}x{height}");
        }
        response
    })
}

async fn ask_openai(question: &str, image_png: &[u8]) -> Result<AgentResponse> {
    let api_key = std::env::var("OPENAI_API_KEY")
        .ok()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| anyhow!("OPENAI_API_KEY is not set"))?;
    let base_url = std::env::var("OPENAI_BASE_URL")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "https://api.openai.com/v1".to_string());
    let model = std::env::var("VOICELENS_MODEL")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "gpt-4o-mini".to_string());
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let payload = build_openai_payload(&model, question, image_png);
    let client = reqwest::Client::builder()
        .user_agent(concat!("voicelens/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .context("failed to build HTTP client")?;
    let response = client
        .post(&url)
        .bearer_auth(api_key)
        .json(&payload)
        .send()
        .await
        .with_context(|| format!("request to {url} failed"))?;
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        let snippet: String = body.chars().take(500).collect();
        bail!("provider error {status}: {snippet}");
    }
    let value: Value = response.json().await.context("invalid provider JSON")?;
    let content = extract_content(&value)
        .ok_or_else(|| anyhow!("provider response did not contain message content"))?;
    parse_agent_response(&content)
}

fn extract_content(value: &Value) -> Option<String> {
    let content = value
        .get("choices")?
        .get(0)?
        .get("message")?
        .get("content")?;
    if let Some(text) = content.as_str() {
        return Some(text.to_string());
    }
    if let Some(parts) = content.as_array() {
        let mut out = String::new();
        for part in parts {
            if let Some(text) = part.get("text").and_then(Value::as_str) {
                out.push_str(text);
            }
        }
        if !out.is_empty() {
            return Some(out);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_response_has_annotation() {
        let response = mock_response("where is the button?");
        assert!(response.answer.contains("where is the button?"));
        assert_eq!(response.annotations.len(), 1);
    }

    #[test]
    fn payload_contains_image_data_url() {
        let payload = build_openai_payload("gpt-4o-mini", "what is this?", b"png-bytes");
        let value = serde_json::to_string(&payload).unwrap();
        assert!(value.contains("data:image/png;base64,"));
        assert!(value.contains("what is this?"));
        assert!(value.contains("gpt-4o-mini"));
    }

    #[test]
    fn extracts_string_and_parts_content() {
        let value = json!({"choices":[{"message":{"content":"hello"}}]});
        assert_eq!(extract_content(&value).as_deref(), Some("hello"));
        let value = json!({"choices":[{"message":{"content":[{"type":"text","text":"a"},{"type":"text","text":"b"}]}}]});
        assert_eq!(extract_content(&value).as_deref(), Some("ab"));
    }
}
