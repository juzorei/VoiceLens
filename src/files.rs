use anyhow::{bail, Context, Result};
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::Path;

fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        bail!("input exceeds {limit} bytes");
    }
    Ok(bytes)
}

pub fn read_annotations(path: &Path) -> Result<String> {
    let bytes = read_limited(path, 2 * 1024 * 1024)
        .with_context(|| format!("failed to read {}", path.display()))?;
    String::from_utf8(bytes).context("annotations must be UTF-8")
}

pub fn read_png(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let bytes = read_limited(path, 64 * 1024 * 1024)
        .with_context(|| format!("failed to read PNG {}", path.display()))?;
    let (width, height) =
        validate_png(&bytes).with_context(|| format!("invalid PNG {}", path.display()))?;
    Ok((width, height, bytes))
}

fn validate_png(bytes: &[u8]) -> Result<(u32, u32)> {
    let mut input = Cursor::new(bytes);
    let mut options = png::DecodeOptions::default();
    options.set_ignore_checksums(false);
    options.set_skip_ancillary_crc_failures(false);
    let mut decoder = png::Decoder::new_with_options(&mut input, options);
    let (width, height) = decoder.read_header_info()?.size();
    if width > 32_768 || height > 32_768 || u64::from(width) * u64::from(height) > 64_000_000 {
        bail!("PNG dimensions exceed 32768 per side or 64 million pixels");
    }
    let mut reader = decoder.read_info()?;
    if reader.info().animation_control.is_some() {
        bail!("expected a still screenshot, not an animated PNG");
    }
    let info = reader.info();
    let depth = info.bit_depth as usize;
    let mut widths = scanline_widths(width, height, info.interlaced);
    let palette_size = if info.color_type == png::ColorType::Indexed {
        let palette = info.palette.as_deref().context("missing PNG palette")?;
        if palette.is_empty() || palette.len() % 3 != 0 || palette.len() / 3 > 1 << depth {
            bail!("invalid PNG palette size");
        }
        Some(palette.len() / 3)
    } else {
        None
    };

    // Decode one row at a time in the original bit depth. Ignore unused padding bits.
    let mut expected = 0u64;
    while let Some(row) = reader.next_row()? {
        let data = row.data();
        expected += 1 + data.len() as u64; // one filter byte per scanline
        if let Some(colors) = palette_size {
            let samples = widths.next().context("unexpected PNG scanline")?;
            let mask = (1 << depth) - 1;
            if colors <= mask
                && (0..samples).any(|x| {
                    let bit = x * depth;
                    let index = usize::from(data[bit / 8]) >> (8 - depth - bit % 8);
                    index & mask >= colors
                })
            {
                bail!("missing PNG palette entry");
            }
        }
    }
    reader.finish()?;
    if input.position() != bytes.len() as u64 {
        bail!("unexpected data after PNG end");
    }
    check_pixel_stream(bytes, expected)?;
    Ok((width, height))
}

// Each Adam7 pass has its own packed rows, with separate padding on the right.
fn scanline_widths(width: u32, height: u32, interlaced: bool) -> impl Iterator<Item = usize> {
    let passes: &[(u32, u32, u32, u32)] = if interlaced {
        &[
            (0, 0, 8, 8),
            (4, 0, 8, 8),
            (0, 4, 4, 8),
            (2, 0, 4, 4),
            (0, 2, 2, 4),
            (1, 0, 2, 2),
            (0, 1, 1, 2),
        ]
    } else {
        &[(0, 0, 1, 1)]
    };
    passes.iter().flat_map(move |&(x, y, dx, dy)| {
        let columns = width.saturating_sub(x).div_ceil(dx);
        let rows = if columns == 0 {
            0
        } else {
            height.saturating_sub(y).div_ceil(dy)
        };
        std::iter::repeat_n(columns as usize, rows as usize)
    })
}

// The PNG reader stops inflating after the expected pixels. Check the complete
// IDAT stream too, so missing trailers or extra rows cannot be embedded silently.
fn check_pixel_stream(bytes: &[u8], expected: u64) -> Result<()> {
    let mut chunks = &bytes[8..];
    let mut stream = flate2::write::ZlibDecoder::new(std::io::sink());
    while !chunks.is_empty() {
        let mut size = [0; 4];
        let mut kind = [0; 4];
        chunks.read_exact(&mut size)?;
        chunks.read_exact(&mut kind)?;
        let (data, rest) = chunks
            .split_at_checked(u32::from_be_bytes(size) as usize)
            .context("truncated PNG chunk")?;
        chunks = rest.get(4..).context("missing PNG checksum")?;
        // Decoders may silently skip malformed animation control chunks.
        if matches!(&kind, b"acTL" | b"fcTL" | b"fdAT") {
            bail!("unexpected animation chunk in a still PNG");
        }
        if &kind == b"IDAT" {
            for block in data.chunks(8192) {
                stream.write_all(block)?;
                if stream.total_out() > expected {
                    bail!("extra PNG pixel data");
                }
            }
        }
    }
    stream.try_finish()?;
    if stream.total_out() != expected {
        bail!("incorrect PNG pixel data length");
    }
    Ok(())
}

pub fn write_output(path: &Path, data: &[u8], inputs: &[Option<&Path>]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // Creating a missing directory can make a path like new/../input resolve.
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(data)?;
    file.as_file().sync_all()?;
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if !meta.is_file() || meta.permissions().readonly() {
                bail!("expected a writable regular output file");
            }
            for input in inputs.iter().flatten() {
                if same_file::is_same_file(input, path)? {
                    bail!("output must not replace an input file");
                }
            }
            file.persist(path)?;
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            file.persist_noclobber(path)?;
        }
        Err(err) => return Err(err.into()),
    }
    Ok(())
}
