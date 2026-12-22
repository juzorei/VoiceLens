# VoiceLens

[![CI](https://github.com/juzorei/VoiceLens/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/juzorei/VoiceLens/actions/workflows/ci.yml)
[![License: AGPL-3.0-only](https://img.shields.io/badge/license-AGPL--3.0--only-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-stable-orange.svg)](https://www.rust-lang.org/)

Read-only voice and screen assistant MVP in Rust: screen capture, microphone WAV recording, OpenAI-compatible audio transcription, mock or OpenAI-compatible annotation requests, and SVG overlay rendering.

## Why VoiceLens

- Read-only by design: no mouse/keyboard injection or computer control.
- Separates capture, recording, model request and overlay rendering into simple commands.
- Mock provider makes the whole pipeline testable offline.
- OpenAI-compatible provider works with any compatible endpoint.

## Pipeline

```text
capture (xcap) ───────────────────────────────┐
                                              ├─> ask (mock / OpenAI-compatible) ─> annotations.json ─> svg overlay
record (cpal) ─> question.wav ─> transcribe ──┘
```

## Quick start

```bash
git clone https://github.com/juzorei/VoiceLens.git
cd VoiceLens
cargo build --release

./target/release/voicelens capture --output screen.png
./target/release/voicelens ask --question "Where is the save button?" --image screen.png --provider mock --output annotations.json
./target/release/voicelens svg --annotations annotations.json --width 1920 --height 1080 --output overlay.svg
```

With an OpenAI-compatible endpoint:

```bash
export OPENAI_API_KEY="sk-..."
export OPENAI_BASE_URL="https://api.openai.com/v1"
export VOICELENS_MODEL="gpt-4o-mini"
export VOICELENS_TRANSCRIBE_MODEL="whisper-1"

./target/release/voicelens ask --question "What is on screen?" --provider openai --output annotations.json
```

Voice input:

```bash
./target/release/voicelens record --seconds 5 --output question.wav
./target/release/voicelens ask --audio question.wav --provider openai --output annotations.json
```

## Voice input

`record` writes a WAV file from the default microphone, and `ask --audio PATH` sends that file to an OpenAI-compatible `POST {OPENAI_BASE_URL}/audio/transcriptions` endpoint as multipart form data (`file` with MIME type `audio/wav`, `model`, `response_format=json`).

- The local WAV file must exist, be non-empty, and start with a valid `RIFF`/`WAVE` header.
- The returned `{"text": "..."}` transcript becomes the question for the provider.
- If `--question` and `--audio` are both provided, the transcript is appended after the question: `<question> <transcript>`.
- At least one of `--question` or `--audio` is required.
- If `--image` is omitted, the current screen is captured as usual, so the spoken question can refer to what is visible.

## Commands

| Command | Description |
| --- | --- |
| `capture --output PATH [--monitor N]` | Save a monitor screenshot as PNG |
| `record --seconds N --output PATH` | Record default microphone to WAV |
| `record --list-devices` | List audio input devices |
| `ask [--question TEXT] [--audio PATH] [--image PATH] [--provider mock|openai] [--output PATH]` | Request annotations; requires `--question`, `--audio`, or both |
| `svg --annotations FILE --width W --height H --output PATH` | Render annotations as SVG |

## Annotation format

```json
{
  "answer": "Click Save in the top-right corner.",
  "annotations": [
    {"kind": "rect", "x": 0.82, "y": 0.04, "w": 0.1, "h": 0.05, "text": "Save"}
  ]
}
```

Coordinates and sizes are normalized to `0..1`. Supported kinds: `circle`, `rect`, `label`.

## Environment

- `OPENAI_API_KEY` — required for `--provider openai` and `--audio`.
- `OPENAI_BASE_URL` — base URL (default `https://api.openai.com/v1`).
- `VOICELENS_MODEL` — annotation model name (default `gpt-4o-mini`).
- `VOICELENS_TRANSCRIBE_MODEL` — transcription model name (default `whisper-1`).

## Limitations

- No realtime voice stream, wake word, push-to-talk, streaming transcription or GUI overlay yet.
- Voice input is file-based WAV recording via `--audio`; live microphone streaming is not implemented.
- Transcription requires an OpenAI-compatible `/audio/transcriptions` endpoint and network access; `mock` only mocks the annotation step.

## Development

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## License

AGPL-3.0-only. See [`LICENSE`](LICENSE).
