mod annotations;
mod audio;
mod capture;
mod files;
mod provider;
mod transcribe;

use annotations::{parse_agent_response, render_svg};
use anyhow::{anyhow, Context, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "voicelens",
    version,
    about = "Read-only voice and screen assistant"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Capture a monitor to a PNG file.
    Capture {
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value_t = 0)]
        monitor: usize,
    },
    /// Record the default microphone to a WAV file.
    Record {
        #[arg(long)]
        seconds: Option<u64>,
        #[arg(long)]
        output: Option<PathBuf>,
        #[arg(long)]
        list_devices: bool,
    },
    /// Capture the screen and ask a provider for annotations (read-only).
    Ask {
        /// Question text. Required unless --audio is provided.
        #[arg(long, required_unless_present = "audio")]
        question: Option<String>,
        /// Transcribe a WAV file and use the transcript as the question (appended to --question when both are set).
        #[arg(long)]
        audio: Option<PathBuf>,
        /// Use an existing screenshot instead of capturing the screen.
        #[arg(long)]
        image: Option<PathBuf>,
        /// Provider: mock or openai.
        #[arg(long, default_value = "mock")]
        provider: String,
        /// Write the JSON response to a file instead of stdout only.
        #[arg(long)]
        output: Option<PathBuf>,
        #[arg(long, default_value_t = 0)]
        monitor: usize,
    },
    /// Render annotations JSON into an SVG overlay.
    Svg {
        #[arg(long)]
        annotations: PathBuf,
        /// Embed an existing PNG at its original size. The SVG will contain the screenshot.
        #[arg(long, value_name = "PNG")]
        image: Option<PathBuf>,
        /// Overlay width (default: 1920). Must match the PNG if supplied.
        #[arg(long)]
        width: Option<u32>,
        /// Overlay height (default: 1080). Must match the PNG if supplied.
        #[arg(long)]
        height: Option<u32>,
        #[arg(long)]
        output: PathBuf,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Capture { output, monitor } => {
            let (width, height, bytes) = capture::capture_to_file(monitor, &output)?;
            println!(
                "captured {width}x{height} monitor {monitor} -> {} ({bytes} bytes)",
                output.display()
            );
        }
        Command::Record {
            seconds,
            output,
            list_devices,
        } => {
            if list_devices {
                let devices = audio::list_input_devices()?;
                if devices.is_empty() {
                    println!("(no input devices)");
                } else {
                    for device in devices {
                        println!("{device}");
                    }
                }
                return Ok(());
            }
            let seconds = seconds.ok_or_else(|| anyhow!("--seconds is required"))?;
            let output = output.ok_or_else(|| anyhow!("--output is required"))?;
            let (rate, channels, samples) = audio::record_wav(seconds, &output)?;
            println!(
                "recorded {samples} samples at {rate} Hz, {channels} ch -> {}",
                output.display()
            );
        }
        Command::Ask {
            question,
            audio,
            image,
            provider,
            output,
            monitor,
        } => {
            let screenshot = image.as_deref().map(files::read_png).transpose()?;
            let mut question = question.unwrap_or_default();
            if let Some(audio_path) = &audio {
                let transcript = transcribe::transcribe_audio(audio_path).await?;
                question = compose_question(&question, &transcript);
            }
            if question.trim().is_empty() {
                return Err(anyhow!(
                    "either --question or --audio must provide a non-empty question"
                ));
            }
            let (width, height, png) = match screenshot {
                Some(screenshot) => screenshot,
                None => capture::capture_png(monitor)?,
            };
            let response = provider::ask(&provider, &question, &png, width, height).await?;
            let json = serde_json::to_string_pretty(&response)?;
            if let Some(output) = output {
                files::write_output(
                    &output,
                    json.as_bytes(),
                    &[image.as_deref(), audio.as_deref()],
                )
                .with_context(|| format!("failed to write {}", output.display()))?;
                eprintln!("wrote {}", output.display());
            }
            println!("{json}");
        }
        Command::Svg {
            annotations,
            image,
            width,
            height,
            output,
        } => {
            let response = parse_agent_response(&files::read_annotations(&annotations)?)?;
            let (width, height, png) = if let Some(path) = &image {
                let (w, h, bytes) = files::read_png(path)?;
                if width.is_some_and(|value| value != w) || height.is_some_and(|value| value != h) {
                    return Err(anyhow!(
                        "--width and --height must match the PNG dimensions ({w}x{h})"
                    ));
                }
                (w, h, Some(bytes))
            } else {
                (width.unwrap_or(1920), height.unwrap_or(1080), None)
            };
            let svg = render_svg(&response, width, height, png.as_deref());
            files::write_output(
                &output,
                svg.as_bytes(),
                &[Some(&annotations), image.as_deref()],
            )
            .with_context(|| format!("failed to write {}", output.display()))?;
            println!("wrote {}", output.display());
        }
    }
    Ok(())
}

fn compose_question(question: &str, transcript: &str) -> String {
    let question = question.trim();
    let transcript = transcript.trim();
    match (question.is_empty(), transcript.is_empty()) {
        (true, _) => transcript.to_string(),
        (false, true) => question.to_string(),
        (false, false) => format!("{question} {transcript}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ask_command() {
        let cli = Cli::try_parse_from([
            "voicelens",
            "ask",
            "--question",
            "where is the button?",
            "--provider",
            "mock",
        ])
        .unwrap();
        match cli.command {
            Command::Ask {
                question,
                audio,
                provider,
                ..
            } => {
                assert_eq!(question.as_deref(), Some("where is the button?"));
                assert!(audio.is_none());
                assert_eq!(provider, "mock");
            }
            _ => panic!("wrong command"),
        }
    }

    #[test]
    fn parses_ask_audio_command() {
        let cli = Cli::try_parse_from([
            "voicelens",
            "ask",
            "--audio",
            "question.wav",
            "--image",
            "screen.png",
            "--provider",
            "mock",
        ])
        .unwrap();
        match cli.command {
            Command::Ask {
                question,
                audio,
                image,
                provider,
                ..
            } => {
                assert!(question.is_none());
                assert_eq!(audio, Some(PathBuf::from("question.wav")));
                assert_eq!(image, Some(PathBuf::from("screen.png")));
                assert_eq!(provider, "mock");
            }
            _ => panic!("wrong command"),
        }
    }

    #[test]
    fn ask_requires_question_or_audio() {
        let result = Cli::try_parse_from(["voicelens", "ask"]);
        assert!(result.is_err());
    }

    #[test]
    fn composes_question_and_transcript() {
        assert_eq!(
            compose_question("look here", "where is save"),
            "look here where is save"
        );
        assert_eq!(compose_question("", "where is save"), "where is save");
        assert_eq!(compose_question("look here", "  "), "look here");
    }

    #[test]
    fn parses_record_devices_command() {
        let cli = Cli::try_parse_from(["voicelens", "record", "--list-devices"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Record {
                list_devices: true,
                ..
            }
        ));
    }
}
