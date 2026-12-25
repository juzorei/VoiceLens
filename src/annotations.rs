use anyhow::{anyhow, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AnnotationKind {
    Circle,
    Rect,
    Label,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Annotation {
    pub kind: AnnotationKind,
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl Annotation {
    /// Clamp normalized coordinates/sizes into the screen bounds.
    pub fn clamped(&self) -> Self {
        let clamp = |value: f64| {
            if value.is_finite() {
                value.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        let default_size = match self.kind {
            AnnotationKind::Label => 0.0,
            AnnotationKind::Circle | AnnotationKind::Rect => 0.08,
        };
        let w = self.w.unwrap_or(default_size);
        let h = self.h.unwrap_or(default_size);
        let x = clamp(self.x);
        let y = clamp(self.y);
        // Keep the shape inside the screen when possible.
        let w = clamp(if w.is_finite() { w } else { default_size }).min(1.0 - x);
        let h = clamp(if h.is_finite() { h } else { default_size }).min(1.0 - y);
        Self {
            kind: self.kind.clone(),
            x,
            y,
            w: (self.w.is_some() || default_size > 0.0).then_some(w),
            h: (self.h.is_some() || default_size > 0.0).then_some(h),
            text: self.text.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct AgentResponse {
    #[serde(default)]
    pub answer: String,
    pub annotations: Vec<Annotation>,
}

/// Parse a model response, accepting raw JSON, ```json fences, or text around a JSON object.
pub fn parse_agent_response(raw: &str) -> Result<AgentResponse> {
    let trimmed = raw.trim();
    let mut candidates = vec![trimmed.to_string()];
    if let Some(start) = trimmed.find("```") {
        let after = &trimmed[start + 3..];
        let after = after.strip_prefix("json").unwrap_or(after);
        let after = after.trim_start_matches(['\r', '\n']);
        if let Some(end) = after.find("```") {
            candidates.push(after[..end].trim().to_string());
        }
    }
    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if end > start {
            candidates.push(trimmed[start..=end].to_string());
        }
    }
    for candidate in candidates {
        if candidate.is_empty() {
            continue;
        }
        if let Ok(response) = serde_json::from_str::<AgentResponse>(&candidate) {
            let annotations = response
                .annotations
                .iter()
                .map(Annotation::clamped)
                .collect();
            return Ok(AgentResponse {
                answer: response.answer,
                annotations,
            });
        }
    }
    Err(anyhow!(
        "could not parse annotations JSON; expected an annotations array with valid shapes"
    ))
}

pub fn render_svg(response: &AgentResponse, width: u32, height: u32, png: Option<&[u8]>) -> String {
    let w = width.max(1) as f64;
    let h = height.max(1) as f64;
    let mut out = String::new();
    out.push_str(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img">"#,
        width = width.max(1),
        height = height.max(1)
    ));
    out.push('\n');
    if !response.answer.is_empty() {
        out.push_str(&format!(
            "<title>{}</title>\n",
            xml_escape(&response.answer)
        ));
    }
    if let Some(png) = png {
        out.push_str(&format!(
            r#"<image width="{width}" height="{height}" href="data:image/png;base64,"#
        ));
        STANDARD.encode_string(png, &mut out);
        out.push_str("\"/>\n");
    }
    for annotation in &response.annotations {
        let annotation = annotation.clamped();
        let x = annotation.x * w;
        let y = annotation.y * h;
        let aw = annotation.w.unwrap_or(0.0) * w;
        let ah = annotation.h.unwrap_or(0.0) * h;
        match annotation.kind {
            AnnotationKind::Circle => {
                out.push_str(&format!(
                    "<ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"none\" stroke=\"#f59e0b\" stroke-width=\"3\"/>\n",
                    x + aw / 2.0,
                    y + ah / 2.0,
                    (aw / 2.0).max(1.0),
                    (ah / 2.0).max(1.0)
                ));
            }
            AnnotationKind::Rect => {
                out.push_str(&format!(
                    "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"none\" stroke=\"#38bdf8\" stroke-width=\"3\" rx=\"4\"/>\n",
                    aw.max(1.0),
                    ah.max(1.0)
                ));
            }
            AnnotationKind::Label => {}
        }
        if let Some(text) = &annotation.text {
            if !text.is_empty() {
                let tx = if w >= 8.0 {
                    x.clamp(4.0, w - 4.0)
                } else {
                    x.clamp(0.0, w)
                };
                let ty = if h >= 20.0 {
                    y.clamp(16.0, h - 4.0)
                } else {
                    y.clamp(0.0, h)
                };
                out.push_str(&format!(
                    "<text x=\"{tx:.1}\" y=\"{ty:.1}\" fill=\"#ffffff\" stroke=\"#111827\" stroke-width=\"4\" paint-order=\"stroke\" font-family=\"sans-serif\" font-size=\"16\">{}</text>\n",
                    xml_escape(text)
                ));
            }
        }
    }
    out.push_str("</svg>");
    out
}

fn xml_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\t' | '\n' | '\r' => escaped.push(ch),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            _ => escaped.push(ch),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_and_fenced_json() {
        let raw = r#"{"answer":"ok","annotations":[{"kind":"rect","x":0.1,"y":0.2,"w":0.3,"h":0.4,"text":"button"}]}"#;
        let parsed = parse_agent_response(raw).unwrap();
        assert_eq!(parsed.answer, "ok");
        assert_eq!(parsed.annotations[0].kind, AnnotationKind::Rect);

        let fenced = format!("Here you go:\n```json\n{raw}\n```\n");
        let parsed = parse_agent_response(&fenced).unwrap();
        assert_eq!(parsed.annotations[0].text.as_deref(), Some("button"));
    }

    #[test]
    fn rejects_missing_annotation_array_but_allows_empty_results() {
        for raw in [r#"{}"#, r#"{"message":"error"}"#, r#"{"answer":"ok"}"#] {
            assert!(parse_agent_response(raw).is_err(), "{raw}");
        }
        let empty = parse_agent_response(r#"{"annotations":[]}"#).unwrap();
        assert!(empty.annotations.is_empty());
        assert!(empty.answer.is_empty());
    }

    #[test]
    fn explicit_zero_sizes_survive_roundtrip_without_regaining_defaults() {
        let raw = r#"{"annotations":[{"kind":"rect","x":0.2,"y":0.3,"w":0,"h":-0.1},{"kind":"circle","x":0.1,"y":0.2}]}"#;
        let response = parse_agent_response(raw).unwrap();
        let saved = serde_json::to_string(&response).unwrap();
        let loaded = parse_agent_response(&saved).unwrap();
        assert_eq!(response, loaded);
        assert_eq!(loaded.annotations[1].w, Some(0.08));
        let svg = render_svg(&loaded, 1920, 1080, None);
        assert!(svg.contains(r#"width="1.0" height="1.0""#));
    }

    #[test]
    fn clamps_coordinates_and_sizes() {
        let annotation = Annotation {
            kind: AnnotationKind::Circle,
            x: 0.95,
            y: -1.0,
            w: Some(0.5),
            h: Some(f64::NAN),
            text: None,
        }
        .clamped();
        assert_eq!(annotation.y, 0.0);
        assert!((annotation.x - 0.95).abs() < 1e-9);
        assert!(annotation.w.unwrap() <= 0.05 + 1e-9);
        assert!(annotation.h.is_some());
    }

    #[test]
    fn renders_svg_on_tiny_canvas_without_panic() {
        let response = AgentResponse {
            answer: "tiny".into(),
            annotations: vec![Annotation {
                kind: AnnotationKind::Rect,
                x: 0.5,
                y: 0.5,
                w: Some(0.5),
                h: Some(0.5),
                text: Some("x".into()),
            }],
        };
        let svg = render_svg(&response, 4, 10, None);
        assert!(svg.contains("<svg"));
        assert!(svg.contains(">x</text>"));
    }

    #[test]
    fn svg_omits_invalid_xml_characters_but_keeps_unicode_and_line_breaks() {
        let response = parse_agent_response(r#"{"answer":"A\u0000B\nC","annotations":[{"kind":"label","x":0,"y":0,"text":"🎯\u000b\uffff"}]}"#).unwrap();
        let svg = render_svg(&response, 240, 160, None);
        assert!(svg.contains("<title>AB\nC</title>"));
        assert!(svg.contains(">🎯</text>"));
    }

    #[test]
    fn renders_svg_with_escaping() {
        let response = AgentResponse {
            answer: "click <here> & now".into(),
            annotations: vec![
                Annotation {
                    kind: AnnotationKind::Rect,
                    x: 0.1,
                    y: 0.1,
                    w: Some(0.2),
                    h: Some(0.2),
                    text: Some("A & B <x>".into()),
                },
                Annotation {
                    kind: AnnotationKind::Circle,
                    x: 0.5,
                    y: 0.5,
                    w: Some(0.1),
                    h: Some(0.1),
                    text: None,
                },
            ],
        };
        let svg = render_svg(&response, 1000, 800, None);
        assert!(svg.contains("<rect"));
        assert!(svg.contains("<ellipse"));
        assert!(svg.contains("A &amp; B &lt;x&gt;"));
        assert!(svg.contains("click &lt;here&gt; &amp; now"));
        assert!(svg.starts_with("<svg"));
        assert!(svg.ends_with("</svg>"));
    }
}
