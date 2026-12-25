# Changelog

All notable changes to VoiceLens are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `svg --image screen.png` embeds a screenshot at its native dimensions under the annotations. The output opens offline without the original PNG.

### Fixed

- Validate still PNG inputs and use their actual sizes in `ask --image` fallback answers.
- Protect `ask` and `svg` inputs from accidental replacement and write results atomically.
- Omit invalid XML characters from SVG text and avoid echoing malformed annotation content in errors.
- Reject empty, incomplete and interrupted microphone recordings before writing the WAV file.
- Keep `ask --output` stdout valid JSON and reject responses missing the `annotations` array.
- Preserve explicit zero sizes when saving, reloading and rendering annotations.

## [1.0.0] - 2026-12-23

### Added

- `voicelens capture` for PNG screenshots of a selected monitor via `xcap` (`--output`, `--monitor`).
- `voicelens record` for fixed-duration WAV recording from the default microphone via `cpal` (`--seconds`, `--output`), with `--list-devices` to list audio input devices.
- 16-bit PCM WAV encoding with support for `f32`, `i16`, and `u16` input sample formats.
- OpenAI-compatible audio transcription client for `POST {OPENAI_BASE_URL}/audio/transcriptions` (multipart WAV upload, `json` response format, `VOICELENS_TRANSCRIBE_MODEL`, configurable base URL, 120-second timeout).
- `voicelens ask --audio PATH` audio question input, including WAV existence, empty-file, and `RIFF`/`WAVE` header validation, and optional combination with `--question`.
- `voicelens ask` annotation requests with `--provider mock` and `--provider openai`, optional `--image`, automatic monitor capture when no image is supplied, JSON output to stdout, and optional `--output` file.
- `mock` annotation provider for offline pipeline testing and an `openai` provider using `POST /chat/completions` with a PNG data URL, bearer authentication, and `VOICELENS_MODEL` (default `gpt-4o-mini`).
- Annotation JSON response validation: raw JSON, fenced JSON, or embedded object extraction; answer and annotation parsing; coordinate and size clamping for `circle`, `rect`, and `label`.
- `voicelens svg` overlay rendering with normalized coordinate scaling, SVG shape and text output, XML escaping for answers and labels, and minimum canvas dimensions.
- Command-line parsing and a unit test suite covering CLI arguments, WAV encoding and validation, transcription requests and responses, provider payloads and content extraction, annotation parsing and clamping, and SVG rendering and escaping (20 tests).
- GitHub Actions CI on Linux and Windows (`cargo fmt`, `cargo clippy --all-targets --locked`, `cargo test --locked`, `cargo build --locked`).
- Tag-driven GitHub Actions release workflow that verifies the `v*` tag against `Cargo.toml`, builds locked Linux x86_64 and Windows x86_64 binaries, packages `.tar.gz`/`.zip` archives with the binary, README, LICENSE, and CHANGELOG, and publishes SHA-256 checksums via GitHub Releases.

[Unreleased]: https://github.com/juzorei/VoiceLens/compare/v1.0.0...HEAD
[1.0.0]: https://github.com/juzorei/VoiceLens/releases/tag/v1.0.0
