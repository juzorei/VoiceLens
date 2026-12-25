use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};
use std::{fs, str};

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_voicelens"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn svg(dir: &Path, output: &str, options: &[&str]) -> Output {
    let mut args = vec!["svg", "--annotations", "marks.json", "--output", output];
    args.extend_from_slice(options);
    run(dir, &args)
}

#[test]
fn svg_embeds_original_png_below_marks_at_native_coordinates() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let marks = r#"{"answer":"Look <here>","annotations":[{"kind":"circle","x":0.2,"y":0.3,"w":0.1,"h":0.2,"text":"2a"}]}"#;
    fs::write(root.join("marks.json"), marks).unwrap();
    image::RgbImage::new(640, 360)
        .save(root.join("screen.png"))
        .unwrap();
    let image = fs::read(root.join("screen.png")).unwrap();
    let result = svg(root, "out/review.svg", &["--image", "screen.png"]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let document = fs::read_to_string(root.join("out/review.svg")).unwrap();
    assert!(document.contains(r#"width="640" height="360" viewBox="0 0 640 360""#));
    assert!(document.contains("<title>Look &lt;here&gt;</title>"));
    let (before, rest) = document.split_once("data:image/png;base64,").unwrap();
    assert!(before.contains("<image "));
    let (data, after) = rest.split_once('"').unwrap();
    assert_eq!(STANDARD.decode(data).unwrap(), image);
    assert!(after.contains(r#"<ellipse cx="160.0" cy="144.0""#));
    assert!(after.contains(">2a</text>"));
    assert!(!document.contains("screen.png"));
    assert_eq!(fs::read(root.join("screen.png")).unwrap(), image);
    assert_eq!(fs::read_to_string(root.join("marks.json")).unwrap(), marks);
}

#[test]
fn svg_keeps_transparent_defaults_and_accepts_empty_marks_on_a_tiny_png() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("marks.json"), r#"{"annotations":[]}"#).unwrap();
    for (options, size) in [
        (&[][..], "1920 1080"),
        (&["--width", "800", "--height", "600"][..], "800 600"),
    ] {
        assert!(svg(root, "out.svg", options).status.success());
        let document = fs::read_to_string(root.join("out.svg")).unwrap();
        assert!(document.contains(&format!(r#"viewBox="0 0 {size}""#)));
        assert!(!document.contains("<image"));
    }
    image::RgbaImage::new(1, 2)
        .save(root.join("tiny.png"))
        .unwrap();
    assert!(
        svg(root, "out.svg", &["--image", "tiny.png", "--width", "1"])
            .status
            .success()
    );
    let document = fs::read_to_string(root.join("out.svg")).unwrap();
    assert!(document.contains(r#"viewBox="0 0 1 2""#));
    assert!(document.contains("<image "));
}

#[test]
fn svg_rejects_conflicting_dimensions_without_replacing_output() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("marks.json"), r#"{"annotations":[]}"#).unwrap();
    image::RgbImage::new(5, 6)
        .save(root.join("screen.png"))
        .unwrap();
    fs::write(root.join("out.svg"), "previous").unwrap();
    for (flag, value) in [("--width", "1920"), ("--height", "1080")] {
        let result = svg(root, "out.svg", &["--image", "screen.png", flag, value]);
        assert!(!result.status.success());
        assert!(str::from_utf8(&result.stderr).unwrap().contains(flag));
        assert_eq!(fs::read(root.join("out.svg")).unwrap(), b"previous");
    }
}

#[test]
fn ask_and_svg_reject_broken_png_data_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("marks.json"), r#"{"annotations":[]}"#).unwrap();
    image::RgbImage::new(40, 30)
        .save(root.join("source.png"))
        .unwrap();
    let image = fs::read(root.join("source.png")).unwrap();
    let mut corrupt = image.clone();
    let data = image.windows(4).position(|s| s == b"IDAT").unwrap() + 4;
    corrupt[data] ^= 0xff;
    let mut extra = image.clone();
    extra.extend_from_slice(b"not part of the image");
    for bytes in [
        b"not a PNG".as_slice(),
        &image[..image.len() - 1],
        &corrupt,
        &extra,
    ] {
        fs::write(root.join("bad.png"), bytes).unwrap();
        let result = run(
            root,
            &[
                "ask",
                "--question",
                "Where?",
                "--image",
                "bad.png",
                "--output",
                "out.json",
            ],
        );
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(!root.join("out.json").exists());
        let result = svg(root, "out.svg", &["--image", "bad.png"]);
        assert!(!result.status.success());
        assert!(str::from_utf8(&result.stderr).unwrap().contains("PNG"));
        assert!(!root.join("out.svg").exists());
    }
}

#[test]
fn svg_requires_a_complete_pixel_stream_and_valid_chunk_checksums() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("marks.json"), r#"{"annotations":[]}"#).unwrap();
    fs::write(root.join("out.svg"), b"original").unwrap();
    // Independent 1x1 fixtures: the first two have a correct IDAT CRC but invalid zlib data.
    for (case, data) in [
        ("missing Adler-32", "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAABklEQVR4nGNgAACiNc+wAAAAAElFTkSuQmCC"),
        ("extra row", "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAADElEQVR4nGNgYGAAAAAEAAH2FzhVAAAAAElFTkSuQmCC"),
        ("invalid tEXt CRC", "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACnRFWHR0aXRsZQB0ZXN0PDr+vAAAAApJREFUeJxjYAAAAAIAAUivpHEAAAAASUVORK5CYII="),
        ("zero-frame acTL", "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACGFjVEwAAAAAAAAAAIlNwBAAAAAKSURBVHicY2AAAAACAAFIr6RxAAAAAElFTkSuQmCC"),
    ] {
        fs::write(root.join("bad.png"), STANDARD.decode(data).unwrap()).unwrap();
        assert!(!svg(root, "out.svg", &["--image", "bad.png"]).status.success(), "{case}");
        assert_eq!(fs::read(root.join("out.svg")).unwrap(), b"original");
    }
}

#[test]
fn indexed_png_requires_palette_entries_for_pixels_but_not_padding_bits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("marks.json"), r#"{"annotations":[]}"#).unwrap();
    for (case, data, valid) in [
        ("Adam7 with nonzero padding", "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABAQMAAAFS3GZcAAAAA1BMVEUAAACnej3aAAAACklEQVR4nGOoBwAAgQCA05RTSgAAAABJRU5ErkJggg==", true),
        ("no palette", "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAMAAAAoyzS7AAAACklEQVR4nGNgAAAAAgABSK+kcQAAAABJRU5ErkJggg==", false),
        ("missing 8-bit index", "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAMAAAAoyzS7AAAAA1BMVEUAAACnej3aAAAACklEQVR4nGNgBAAAAwACS/Xd6gAAAABJRU5ErkJggg==", false),
        ("missing 1-bit index", "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABAQMAAAAl21bKAAAAA1BMVEUAAACnej3aAAAACklEQVR4nGNoAAAAggCBd81ytgAAAABJRU5ErkJggg==", false),
    ] {
        fs::write(root.join("indexed.png"), STANDARD.decode(data).unwrap()).unwrap();
        assert_eq!(svg(root, "out.svg", &["--image", "indexed.png"]).status.success(), valid, "{case}");
    }
}

#[test]
fn exports_cannot_replace_source_files_or_their_hard_links() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let marks = r#"{"annotations":[]}"#;
    fs::write(root.join("marks.json"), marks).unwrap();
    image::RgbaImage::new(5, 6)
        .save(root.join("screen.png"))
        .unwrap();
    let original = fs::read(root.join("screen.png")).unwrap();
    fs::hard_link(root.join("screen.png"), root.join("alias.svg")).unwrap();
    assert!(!svg(root, "./marks.json", &[]).status.success());
    assert!(!svg(root, "fresh/../marks.json", &[]).status.success());
    for output in ["screen.png", "alias.svg", "new/../screen.png"] {
        assert!(!svg(root, output, &["--image", "screen.png"])
            .status
            .success());
        let result = run(
            root,
            &[
                "ask",
                "--question",
                "Where?",
                "--image",
                "screen.png",
                "--output",
                output,
            ],
        );
        assert!(!result.status.success());
        assert_eq!(fs::read(root.join(output)).unwrap(), original);
    }
    assert_eq!(fs::read_to_string(root.join("marks.json")).unwrap(), marks);
}

#[test]
fn oversized_inputs_are_rejected_before_rendering() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("marks.json"), r#"{"annotations":[]}"#).unwrap();
    image::GrayImage::new(32_769, 1)
        .save(root.join("wide.png"))
        .unwrap();
    let result = svg(root, "out.svg", &["--image", "wide.png"]);
    assert!(!result.status.success());
    assert!(str::from_utf8(&result.stderr)
        .unwrap()
        .contains("dimensions"));
    let padded = format!(r#"{{"annotations":[]}}{}"#, " ".repeat(2 * 1024 * 1024));
    fs::write(root.join("marks.json"), padded).unwrap();
    assert!(!svg(root, "out.svg", &[]).status.success());
    assert!(!root.join("out.svg").exists());
}

#[test]
fn invalid_annotations_never_echo_source_text_or_replace_output() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("marks.json"), r#"{"answer":"omitted fixture"}"#).unwrap();
    fs::write(root.join("out.svg"), "previous").unwrap();
    let result = svg(root, "out.svg", &[]);
    assert!(!result.status.success());
    assert!(!str::from_utf8(&result.stderr)
        .unwrap()
        .contains("omitted fixture"));
    assert_eq!(fs::read(root.join("out.svg")).unwrap(), b"previous");
}

#[test]
fn ask_uses_the_png_dimensions_when_the_provider_omits_its_answer() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    image::RgbImage::new(37, 23)
        .save(dir.path().join("sample.png"))
        .unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/v1", server.local_addr().unwrap());
    let reply = std::thread::spawn(move || {
        let (mut socket, _) = server.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut request = BufReader::new(&socket);
        let mut length = None;
        for line in request.by_ref().lines() {
            let line = line.unwrap();
            if line.is_empty() {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = Some(value.trim().parse::<usize>().unwrap());
            }
        }
        request.read_exact(&mut vec![0; length.unwrap()]).unwrap();
        let body = r#"{"choices":[{"message":{"content":"{\"annotations\":[]}"}}]}"#;
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    let output = Command::new(env!("CARGO_BIN_EXE_voicelens"))
        .current_dir(dir.path())
        .env("OPENAI_BASE_URL", endpoint)
        .env("OPENAI_API_KEY", "unused")
        .env("NO_PROXY", "127.0.0.1")
        .args([
            "ask",
            "--provider",
            "openai",
            "--question",
            "Where?",
            "--image",
            "sample.png",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    reply.join().unwrap();
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["answer"], "Screen 37x23");
}

#[test]
fn ask_stdout_is_json_even_when_writing_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("test.png");
    image::RgbImage::new(2, 2).save(&png).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_voicelens"))
        .current_dir(dir.path())
        .args([
            "ask",
            "--provider",
            "mock",
            "--question",
            "Where?",
            "--image",
        ])
        .arg(&png)
        .args(["--output", "out/result.json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["answer"], "Mock answer for: Where?");
    let saved = fs::read(dir.path().join("out/result.json")).unwrap();
    assert_eq!(response, serde_json::from_slice::<Value>(&saved).unwrap());
}
