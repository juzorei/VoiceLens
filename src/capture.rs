use anyhow::{anyhow, Context, Result};
use std::path::Path;

pub fn capture_png(monitor_index: usize) -> Result<(u32, u32, Vec<u8>)> {
    let monitors = xcap::Monitor::all().context("failed to enumerate monitors")?;
    let monitor = monitors.get(monitor_index).ok_or_else(|| {
        anyhow!(
            "monitor index {monitor_index} not found (have {})",
            monitors.len()
        )
    })?;
    let image = monitor
        .capture_image()
        .context("failed to capture screen")?;
    let width = image.width();
    let height = image.height();
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .context("failed to encode PNG")?;
    Ok((width, height, bytes))
}

pub fn capture_to_file(monitor_index: usize, output: &Path) -> Result<(u32, u32, usize)> {
    let (width, height, bytes) = capture_png(monitor_index)?;
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(output, &bytes)
        .with_context(|| format!("failed to write {}", output.display()))?;
    Ok((width, height, bytes.len()))
}

#[cfg(test)]
mod tests {
    use image::RgbaImage;

    #[test]
    fn encodes_png_signature() {
        let image = RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255]));
        let mut bytes = Vec::new();
        image
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        assert_eq!(
            &bytes[..8],
            &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
        );
    }
}
