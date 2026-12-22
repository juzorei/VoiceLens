mod annotations;
mod audio;
mod capture;
mod provider;

use annotations::{parse_agent_response, render_svg};
use anyhow::{anyhow, Context, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "voicelens",
    version,
    about = "Read-only voice and screen assistant MVP"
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
        #[arg(long)]
        question: String,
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
        #[arg(long, default_value_t = 1920)]
        width: u32,
        #[arg(long, default_value_t = 1080)]
        height: u32,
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
            image,
            provider,
            output,
            monitor,
        } => {
            let (png, width, height) = match image {
                Some(path) => {
                    let bytes = std::fs::read(&path)
                        .with_context(|| format!("failed to read {}", path.display()))?;
                    (bytes, 0, 0)
                }
                None => {
                    let (width, height, bytes) = capture::capture_png(monitor)?;
                    (bytes, width, height)
                }
            };
            let response = provider::ask(&provider, &question, &png, width, height).await?;
            let json = serde_json::to_string_pretty(&response)?;
            if let Some(output) = output {
                if let Some(parent) = output.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)?;
                    }
                }
                std::fs::write(&output, &json)
                    .with_context(|| format!("failed to write {}", output.display()))?;
                println!("wrote {}", output.display());
            }
            println!("{json}");
        }
        Command::Svg {
            annotations,
            width,
            height,
            output,
        } => {
            let raw = std::fs::read_to_string(&annotations)
                .with_context(|| format!("failed to read {}", annotations.display()))?;
            let response = parse_agent_response(&raw)?;
            let svg = render_svg(&response, width, height);
            if let Some(parent) = output.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            std::fs::write(&output, svg)
                .with_context(|| format!("failed to write {}", output.display()))?;
            println!("wrote {}", output.display());
        }
    }
    Ok(())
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
                question, provider, ..
            } => {
                assert_eq!(question, "where is the button?");
                assert_eq!(provider, "mock");
            }
            _ => panic!("wrong command"),
        }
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
