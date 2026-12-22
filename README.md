# VoiceLens

Read-only voice and screen assistant MVP in Rust: screen capture, microphone WAV recording, mock or OpenAI-compatible annotation requests, and SVG overlay rendering.

## Build

```bash
cargo build --release
```

## Commands

```bash
voicelens capture --output screen.png
voicelens record --list-devices
voicelens record --seconds 5 --output voice.wav
voicelens ask --question "Where is the save button?" --image screen.png --provider mock --output annotations.json
voicelens ask --question "What is on screen?" --provider openai --output annotations.json
voicelens svg --annotations annotations.json --width 1920 --height 1080 --output overlay.svg
```

## Environment

- `OPENAI_API_KEY` — required for `--provider openai`.
- `OPENAI_BASE_URL` — OpenAI-compatible base URL (default `https://api.openai.com/v1`).
- `VOICELENS_MODEL` — model name (default `gpt-4o-mini`).

## Notes

- Read-only: no mouse/keyboard injection or computer control.
- `record` and `ask` are separate commands in 1.0.

## Limitations

- No realtime voice stream, wake word, push-to-talk or GUI overlay.
- No audio transcription pipeline.

## License

AGPL-3.0-only. See `LICENSE`.
