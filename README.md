# VoiceLens

[![CI](https://github.com/juzorei/VoiceLens/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/juzorei/VoiceLens/actions/workflows/ci.yml)
[![Release](https://github.com/juzorei/VoiceLens/actions/workflows/release.yml/badge.svg)](https://github.com/juzorei/VoiceLens/actions/workflows/release.yml)
[![Latest release](https://img.shields.io/github/v/release/juzorei/VoiceLens?display_name=tag)](https://github.com/juzorei/VoiceLens/releases)
[![License: AGPL-3.0-only](https://img.shields.io/badge/license-AGPL--3.0--only-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-stable-orange.svg)](https://www.rust-lang.org/)

Read-only voice and screen assistant written in Rust. VoiceLens captures a monitor to PNG, records the default microphone to WAV, transcribes audio through an OpenAI-compatible endpoint, requests annotations from a mock or OpenAI-compatible vision provider, and renders the annotations as an SVG overlay.

## Why VoiceLens

- Read-only by design: it only captures screenshots, records audio, calls model endpoints, and writes local files. It does not inject mouse or keyboard input or control the computer.
- Composable CLI: `capture`, `record`, `ask`, and `svg` can be used separately or together.
- Testable offline: the `mock` annotation provider makes the annotation pipeline usable without network access.
- OpenAI-compatible: the `openai` provider and transcription client work with any compatible base URL.
- Cross-platform: CI and release builds cover Linux x86_64 and Windows x86_64.

## Architecture

```text
capture (xcap) ───────────────────────────────┐
                                              ├─> ask (mock / openai) ─> annotations.json ─> svg overlay
record (cpal) ─> question.wav ─> transcribe ──┘
```

| Module | Responsibility |
| --- | --- |
| `src/main.rs` | `clap` CLI definition, question composition, command output |
| `src/capture.rs` | Monitor enumeration and PNG capture via `xcap` |
| `src/files.rs` | Bounded file reads, PNG validation and atomic `ask` / `svg` output |
| `src/audio.rs` | Input device listing, microphone recording via `cpal`, 16-bit PCM WAV encoding |
| `src/transcribe.rs` | WAV header validation and OpenAI-compatible `/audio/transcriptions` requests |
| `src/provider.rs` | `mock` and `openai` annotation providers, request building, response content extraction |
| `src/annotations.rs` | Annotation JSON parsing and validation, coordinate clamping, SVG rendering and XML escaping |

## Installation

### Prebuilt binaries

Prebuilt archives are published to [GitHub Releases](https://github.com/juzorei/VoiceLens/releases) for:

| Platform | Target | Archive (v1.0.0) |
| --- | --- | --- |
| Linux x86_64 | `x86_64-unknown-linux-gnu` | `voicelens-v1.0.0-x86_64-unknown-linux-gnu.tar.gz` |
| Windows x86_64 | `x86_64-pc-windows-msvc` | `voicelens-v1.0.0-x86_64-pc-windows-msvc.zip` |

Each archive contains a `voicelens-v1.0.0-<target>/` directory with the binary (`voicelens`, or `voicelens.exe` on Windows), `README.md`, `LICENSE`, and `CHANGELOG.md`. SHA-256 checksums for both archives are published in `voicelens-v1.0.0-SHA256SUMS.txt`.

Linux:

```bash
sha256sum --ignore-missing -c voicelens-v1.0.0-SHA256SUMS.txt
tar -xzf voicelens-v1.0.0-x86_64-unknown-linux-gnu.tar.gz
sudo install -m 0755 voicelens-v1.0.0-x86_64-unknown-linux-gnu/voicelens /usr/local/bin/voicelens
```

Windows (PowerShell):

```powershell
# Compare this hash with the .zip line in voicelens-v1.0.0-SHA256SUMS.txt
(Get-FileHash .\voicelens-v1.0.0-x86_64-pc-windows-msvc.zip -Algorithm SHA256).Hash
Expand-Archive .\voicelens-v1.0.0-x86_64-pc-windows-msvc.zip -DestinationPath .
.\voicelens-v1.0.0-x86_64-pc-windows-msvc\voicelens.exe --version
```

The Linux archive is built on GitHub Actions `ubuntu-latest`. If your distribution has an older glibc than the archive requires, build from source.

### Build from source

Prerequisites: a stable Rust toolchain and a C compiler. On Linux, the `xcap` and `cpal` dependencies also need development packages (Ubuntu/Debian shown):

```bash
sudo apt-get update
sudo apt-get install -y \
  libasound2-dev libxcb1-dev libxcb-randr0-dev libxcb-shm0-dev \
  libxcb-xfixes0-dev libxcb-shape0-dev libxcb-xinerama0-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libpipewire-0.3-dev libspa-0.2-dev libdbus-1-dev \
  libegl1-mesa-dev libgl1-mesa-dev libgbm-dev \
  pkg-config clang libclang-dev
```

Build with the committed lockfile:

```bash
git clone https://github.com/juzorei/VoiceLens.git
cd VoiceLens
cargo build --release --locked
```

The binary is written to `target/release/voicelens` (`target\release\voicelens.exe` on Windows).

## Quick start

```bash
./target/release/voicelens capture --output screen.png
./target/release/voicelens ask --question "Where is the save button?" --image screen.png --provider mock --output annotations.json
./target/release/voicelens svg --annotations annotations.json --width 1920 --height 1080 --output overlay.svg
```

### Review a saved plan offline (source build)

Given a saved SpokenDesk plan and the PNG it was planned against, run:

```bash
spokendesk preview plan.json --annotations marks.json
voicelens svg --annotations marks.json --image screen.png --output review.svg
```

Open `review.svg` in a browser. The numbered marks show positions, not actions being executed. Neither command needs a running desktop, a model or a network connection. You can also use any annotations file in the [format below](#annotation-format).

**The SVG contains the entire PNG, including any metadata.** Treat it like the screenshot itself. Omit `--image` for a transparent overlay without the screenshot.

### Ask a provider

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

## Commands and options

Run `voicelens --help` or `voicelens <command> --help` for the built-in help.

### `capture`

| Option | Default | Description |
| --- | --- | --- |
| `--output PATH` | required | Destination PNG path; parent directories are created |
| `--monitor N` | `0` | Zero-based index of the monitor to capture |

### `record`

| Option | Default | Description |
| --- | --- | --- |
| `--list-devices` | off | List available audio input devices and exit |
| `--seconds N` | required unless `--list-devices` | Recording duration in seconds; must be greater than zero |
| `--output PATH` | required unless `--list-devices` | Destination WAV path; parent directories are created |

`record` uses the default input device and writes 16-bit PCM WAV. A stream error, empty input or incomplete final frame fails the command without replacing the output file. With `--list-devices`, `--seconds` and `--output` are not needed.

### `ask`

| Option | Default | Description |
| --- | --- | --- |
| `--question TEXT` | none | Question for the provider; required unless `--audio` is provided |
| `--audio PATH` | none | WAV file to transcribe; the transcript becomes the question or is appended to `--question` |
| `--image PATH` | none | Use a still PNG file instead of capturing the screen |
| `--provider mock` or `openai` | `mock` | Annotation provider (case-insensitive) |
| `--output PATH` | none | Write pretty-printed response JSON to a file; parent directories are created |
| `--monitor N` | `0` | Monitor to capture when `--image` is omitted |

The validated JSON response is always printed to stdout; with `--output` it is also written to the file.

### `svg`

| Option | Default | Description |
| --- | --- | --- |
| `--annotations FILE` | required | UTF-8 annotations JSON, up to 2 MiB |
| `--image PNG` | none | Embed the original PNG as the background and use its pixel dimensions |
| `--width W` | `1920` | Transparent overlay width; must match the PNG if both options are given |
| `--height H` | `1080` | Transparent overlay height; must match the PNG if both options are given |
| `--output PATH` | required | Destination SVG path; parent directories are created |

Both `svg` and `ask` check the entire input PNG before use. Supply a still PNG up to 64 MiB, with at most 32,768 pixels per side and 64 million pixels in total. Use a separate output path: both commands reject inputs as destinations, including hard links. They can replace an existing writable regular output file.

## Voice input

`record` writes a WAV file from the default microphone, and `ask --audio PATH` sends that file to an OpenAI-compatible `POST {OPENAI_BASE_URL}/audio/transcriptions` endpoint as multipart form data:

- `file` - the WAV bytes with the input file name and MIME type `audio/wav`
- `model` - `VOICELENS_TRANSCRIBE_MODEL` (default `whisper-1`)
- `response_format` - `json`

The request uses `OPENAI_API_KEY` as a bearer token and times out after 120 seconds. The response must be JSON with a string `text` field; non-2xx responses fail with the HTTP status and up to 500 characters of the response body.

Before uploading, the file must exist, be non-empty, and start with a `RIFF`/`WAVE` header (the first 12 bytes are checked). The transcript becomes the question for the provider:

- If `--question` and `--audio` are both provided, the transcript is appended after the question: `<question> <transcript>`.
- At least one of `--question` or `--audio` is required; if the combined question is empty, `ask` fails.
- If `--image` is omitted, the current screen (or `--monitor N`) is captured, so the spoken question can refer to what is visible.

`ask --audio` always performs real transcription against the configured endpoint, even with `--provider mock`.

## Providers

- **`mock`** (default) - no network request. Returns `{"answer": "Mock answer for: <question>", "annotations": [{"kind": "rect", "x": 0.1, "y": 0.1, "w": 0.3, "h": 0.08, "text": "mock annotation"}]}`. Image data is ignored, though `ask` still captures the selected monitor when `--image` is omitted.
- **`openai`** - requires a non-empty `OPENAI_API_KEY`. Sends a JSON `POST {OPENAI_BASE_URL}/chat/completions` request with bearer authentication and a 60-second timeout. The payload uses `VOICELENS_MODEL` (default `gpt-4o-mini`), a system message instructing the model to return only the annotation JSON, and a user message containing the question text plus the image as a `data:image/png;base64,...` URL. The response content is read from `choices[0].message.content`, either as a string or as an array of text parts, and must pass annotation JSON validation.

The `openai` provider reports HTTP errors with the status code and up to 500 characters of the response body; missing message content or malformed annotation JSON is also reported as an error. Responses from either provider are clamped before SVG rendering.

## Annotation format

```json
{
  "answer": "Click Save in the top-right corner.",
  "annotations": [
    {"kind": "rect", "x": 0.82, "y": 0.04, "w": 0.1, "h": 0.05, "text": "Save"}
  ]
}
```

- `answer` - text answer shown in the SVG `<title>` when non-empty.
- `annotations` - required array of annotations; may be empty.
- `kind` - one of `circle`, `rect`, `label`.
- `x`, `y` - required normalized coordinates in `0..1` relative to the screenshot top-left.
- `w`, `h` - optional normalized sizes in `0..1`; default `0.08` for `circle`/`rect` and `0` for `label`.
- `text` - optional label text.

Response parsing accepts raw JSON, JSON inside a `` ```json `` code fence, or a JSON object embedded in surrounding text. Parsed annotations are validated and clamped:

- `x` and `y` are clamped to `0..1`; non-finite values become `0`.
- `w` and `h` are clamped to `0..1` and limited so the shape stays inside the canvas (`w <= 1 - x`, `h <= 1 - y`); non-finite sizes fall back to the kind's default.
- Malformed JSON, missing required fields, or unknown `kind` values are rejected.

If the parsed answer is empty, `ask` substitutes `Screen WIDTHxHEIGHT` using the dimensions of the captured screen or the supplied PNG.

### SVG rendering

`svg` parses the annotations file with the same tolerant parser and renders an SVG overlay:

- `circle` draws an amber ellipse, `rect` draws a light-blue rounded rectangle, and `label` draws no shape.
- Any annotation with non-empty `text` draws a white, dark-outlined sans-serif label near `(x, y)`; the label position is clamped inside the canvas.
- Shapes have a minimum rendered size of 1 pixel, and `--width`/`--height` values below 1 are rendered as 1.
- `answer` and annotation text are XML-escaped (`&`, `<`, `>`, `"`, `'`), so model output cannot inject markup.

## Environment variables

Empty values are treated as unset.

| Variable | Used by | Default | Description |
| --- | --- | --- | --- |
| `OPENAI_API_KEY` | `ask --provider openai`, `ask --audio` | none | Bearer token for OpenAI-compatible requests; must be non-empty for those paths |
| `OPENAI_BASE_URL` | `ask --provider openai`, `ask --audio` | `https://api.openai.com/v1` | Base URL for `/chat/completions` and `/audio/transcriptions`; trailing slashes are trimmed |
| `VOICELENS_MODEL` | `ask --provider openai` | `gpt-4o-mini` | Vision chat model name |
| `VOICELENS_TRANSCRIBE_MODEL` | `ask --audio` | `whisper-1` | Audio transcription model name |

`--provider mock` needs no environment variables; `--audio` still needs `OPENAI_API_KEY` and a transcription endpoint.

## Limitations

- Read-only by design: no mouse or keyboard injection, no remote control, and no desktop GUI overlay. `svg` writes an SVG file; displaying or compositing it over the screen is left to other tools.
- No realtime audio or streaming: no wake word, push-to-talk, voice activity detection, streaming transcription, or live microphone streaming. `record` captures a fixed `--seconds` duration and `--audio` works on WAV files.
- `--audio` only checks that the file is non-empty and begins with a `RIFF`/`WAVE` header; it does not fully parse or convert arbitrary WAV encodings. The transcription endpoint must accept the uploaded file.
- Transcription always requires an OpenAI-compatible `/audio/transcriptions` endpoint and network access; `mock` only mocks the annotation provider step.
- `ask --provider openai` sends the full screenshot to your configured endpoint. Use `svg` with local annotations if you only need to review a screenshot offline.
- Recording depends on the OS default input device and supported sample formats (`f32`, `i16`, `u16`); other formats fail with an error. Screen capture and microphone access may require OS permissions or an active desktop session.
- Each `ask` handles a single screenshot and a single question; there is no conversation history, retry logic, or request cache.
- Release binaries are provided for Linux x86_64 and Windows x86_64 only. macOS is not built or tested. The Linux binary is built on GitHub Actions `ubuntu-latest` and may require a newer glibc than older distributions provide; build from source in that case.
- The Linux `record` path depends on ALSA and desktop capture depends on X11/Wayland libraries; headless environments without those services may fail to enumerate devices or monitors.

## Development

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo build --release --locked
```

GitHub Actions runs formatting, Clippy, tests, and builds on Linux and Windows. The release workflow (`.github/workflows/release.yml`) runs on `v*` tags, checks that the tag matches the version in `Cargo.toml`, builds both targets with `--locked`, and publishes archives with SHA-256 checksums to GitHub Releases.

## License

AGPL-3.0-only. See [`LICENSE`](LICENSE).
