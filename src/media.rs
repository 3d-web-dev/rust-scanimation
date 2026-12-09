//! Pure-Rust image/animation decoding (GIF, JPEG, PNG) and animated GIF encoding.

use std::fmt;
use std::io::Cursor;

use gif::{ColorOutput, DecodeOptions, DisposalMethod, Encoder, Frame, Repeat};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

/// Maximum edge dimension for decoded source frames to keep 60 FPS WASM processing smooth.
pub const MAX_SOURCE_DIM: u32 = 720;

/// Single RGBA frame from an uploaded image or animated GIF.
#[derive(Debug, Clone)]
pub struct SourceFrame {
    pub rgba: Vec<u8>,
    pub delay_ms: u32,
}

/// Decoded media container (single image or multi-frame animated GIF).
#[derive(Debug, Clone)]
pub struct SourceMedia {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<SourceFrame>,
    pub total_duration_ms: u32,
}

impl SourceMedia {
    /// Construct a single-frame media source from raw RGBA bytes.
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, MediaError> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or(MediaError::InvalidDimensions)?;
        if width == 0 || height == 0 || rgba.len() != expected {
            return Err(MediaError::InvalidDimensions);
        }
        let (w, h, scaled) = downscale_if_needed(width, height, rgba, MAX_SOURCE_DIM);
        Ok(Self {
            width: w,
            height: h,
            frames: vec![SourceFrame {
                rgba: scaled,
                delay_ms: 100,
            }],
            total_duration_ms: 100,
        })
    }

    /// Return the frame index active at `elapsed_ms` (wrapping cleanly).
    pub fn frame_index_at(&self, elapsed_ms: f64) -> usize {
        if self.frames.len() <= 1 || self.total_duration_ms == 0 {
            return 0;
        }
        let total = f64::from(self.total_duration_ms);
        let mut t = elapsed_ms.rem_euclid(total);
        for (idx, frame) in self.frames.iter().enumerate() {
            let d = f64::from(frame.delay_ms.max(10));
            if t < d {
                return idx;
            }
            t -= d;
        }
        self.frames.len() - 1
    }

    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }
}

/// Errors returned by image/GIF decoding or encoding.
#[derive(Debug, Clone)]
pub enum MediaError {
    UnsupportedFormat,
    InvalidDimensions,
    DecodeFailed(String),
    EncodeFailed(String),
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedFormat => {
                write!(f, "Unsupported image format (expected GIF, JPEG, or PNG)")
            }
            Self::InvalidDimensions => write!(f, "Invalid image dimensions or buffer size"),
            Self::DecodeFailed(msg) => write!(f, "Failed to decode media: {msg}"),
            Self::EncodeFailed(msg) => write!(f, "Failed to encode GIF: {msg}"),
        }
    }
}

impl std::error::Error for MediaError {}

/// Auto-detect and decode GIF, JPEG, or PNG bytes into `SourceMedia`.
pub fn decode_bytes(bytes: &[u8]) -> Result<SourceMedia, MediaError> {
    if bytes.len() < 6 {
        return Err(MediaError::UnsupportedFormat);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        decode_gif(bytes)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        decode_jpeg(bytes)
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        decode_png(bytes)
    } else {
        Err(MediaError::UnsupportedFormat)
    }
}

fn decode_gif(bytes: &[u8]) -> Result<SourceMedia, MediaError> {
    let mut opts = DecodeOptions::new();
    opts.set_color_output(ColorOutput::RGBA);
    let mut decoder = opts
        .read_info(Cursor::new(bytes))
        .map_err(|e| MediaError::DecodeFailed(e.to_string()))?;

    let width = u32::from(decoder.width());
    let height = u32::from(decoder.height());
    if width == 0 || height == 0 {
        return Err(MediaError::InvalidDimensions);
    }

    let canvas_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or(MediaError::InvalidDimensions)?;

    let mut canvas = vec![0u8; canvas_len];
    let mut previous_canvas = vec![0u8; canvas_len];
    let mut frames = Vec::new();
    let mut total_duration_ms: u32 = 0;

    // Limit animated GIF frames to avoid excessive memory on massive uploads
    const MAX_GIF_FRAMES: usize = 300;

    while let Some(frame) = decoder
        .read_next_frame()
        .map_err(|e| MediaError::DecodeFailed(e.to_string()))?
    {
        if frames.len() >= MAX_GIF_FRAMES {
            break;
        }
        let dispose = frame.dispose;
        if dispose == DisposalMethod::Previous {
            previous_canvas.copy_from_slice(&canvas);
        }

        let fx = usize::from(frame.left);
        let fy = usize::from(frame.top);
        let fw = usize::from(frame.width);
        let fh = usize::from(frame.height);
        let cw = width as usize;
        let ch = height as usize;

        for row in 0..fh {
            let dy = fy + row;
            if dy >= ch {
                break;
            }
            for col in 0..fw {
                let dx = fx + col;
                if dx >= cw {
                    break;
                }
                let src_idx = (row * fw + col) * 4;
                if src_idx + 3 >= frame.buffer.len() {
                    continue;
                }
                let a = frame.buffer[src_idx + 3];
                if a > 0 {
                    let dst_idx = (dy * cw + dx) * 4;
                    canvas[dst_idx] = frame.buffer[src_idx];
                    canvas[dst_idx + 1] = frame.buffer[src_idx + 1];
                    canvas[dst_idx + 2] = frame.buffer[src_idx + 2];
                    canvas[dst_idx + 3] = a;
                }
            }
        }

        // Standard browser behavior: GIF delays <= 1 centisecond (10ms) default to 100ms
        let delay_ms = if frame.delay <= 1 {
            100
        } else {
            u32::from(frame.delay) * 10
        };

        let (_, _, scaled) = downscale_if_needed(width, height, canvas.clone(), MAX_SOURCE_DIM);
        frames.push(SourceFrame {
            rgba: scaled,
            delay_ms,
        });
        total_duration_ms = total_duration_ms.saturating_add(delay_ms);

        match dispose {
            DisposalMethod::Background => {
                for row in 0..fh {
                    let dy = fy + row;
                    if dy >= ch {
                        break;
                    }
                    for col in 0..fw {
                        let dx = fx + col;
                        if dx >= cw {
                            break;
                        }
                        let dst_idx = (dy * cw + dx) * 4;
                        canvas[dst_idx..dst_idx + 4].fill(0);
                    }
                }
            }
            DisposalMethod::Previous => {
                canvas.copy_from_slice(&previous_canvas);
            }
            DisposalMethod::Keep | DisposalMethod::Any => {}
        }
    }

    if frames.is_empty() {
        return Err(MediaError::DecodeFailed("GIF contained no frames".into()));
    }

    let (out_w, out_h) = compute_scaled_dims(width, height, MAX_SOURCE_DIM);
    Ok(SourceMedia {
        width: out_w,
        height: out_h,
        frames,
        total_duration_ms: total_duration_ms.max(100),
    })
}

fn decode_jpeg(bytes: &[u8]) -> Result<SourceMedia, MediaError> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(bytes, options);
    let pixels = decoder
        .decode()
        .map_err(|e| MediaError::DecodeFailed(format!("{e:?}")))?;
    let info = decoder
        .info()
        .ok_or_else(|| MediaError::DecodeFailed("Missing JPEG header info".into()))?;
    let w = u32::from(info.width);
    let h = u32::from(info.height);
    let expected_px = (w as usize).saturating_mul(h as usize);

    // `zune-jpeg` keeps 1-channel grayscale JPEGs as Luma even when RGBA is requested;
    // normalize any output layout cleanly to RGBA8.
    let rgba = match decoder.get_output_colorspace() {
        Some(ColorSpace::RGBA) if pixels.len() == expected_px * 4 => pixels,
        Some(ColorSpace::RGB) if pixels.len() == expected_px * 3 => {
            let mut out = Vec::with_capacity(expected_px * 4);
            for chunk in pixels.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        Some(ColorSpace::Luma) if pixels.len() == expected_px => {
            let mut out = Vec::with_capacity(expected_px * 4);
            for &g in &pixels {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        Some(ColorSpace::LumaA) if pixels.len() == expected_px * 2 => {
            let mut out = Vec::with_capacity(expected_px * 4);
            for chunk in pixels.chunks_exact(2) {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        Some(ColorSpace::CMYK) if pixels.len() == expected_px * 4 => {
            let mut out = Vec::with_capacity(expected_px * 4);
            for chunk in pixels.chunks_exact(4) {
                let c = f32::from(chunk[0]) / 255.0;
                let m = f32::from(chunk[1]) / 255.0;
                let y = f32::from(chunk[2]) / 255.0;
                let k = f32::from(chunk[3]) / 255.0;
                let r = ((1.0 - c) * (1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
                let g = ((1.0 - m) * (1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
                let b = ((1.0 - y) * (1.0 - k) * 255.0).round().clamp(0.0, 255.0) as u8;
                out.extend_from_slice(&[r, g, b, 255]);
            }
            out
        }
        _ if pixels.len() == expected_px * 4 => pixels,
        _ if pixels.len() == expected_px * 3 => {
            let mut out = Vec::with_capacity(expected_px * 4);
            for chunk in pixels.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        _ if pixels.len() == expected_px => {
            let mut out = Vec::with_capacity(expected_px * 4);
            for &g in &pixels {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        _ => return Err(MediaError::InvalidDimensions),
    };

    SourceMedia::from_rgba(w, h, rgba)
}

fn decode_png(bytes: &[u8]) -> Result<SourceMedia, MediaError> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| MediaError::DecodeFailed(e.to_string()))?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| MediaError::DecodeFailed(e.to_string()))?;
    let src = &buf[..info.buffer_size()];
    let pixel_count = (info.width as usize) * (info.height as usize);
    let mut rgba = Vec::with_capacity(pixel_count * 4);

    match info.color_type {
        png::ColorType::Rgba => rgba.extend_from_slice(src),
        png::ColorType::Rgb => {
            for chunk in src.chunks_exact(3) {
                rgba.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
        }
        png::ColorType::Grayscale => {
            for &g in src {
                rgba.extend_from_slice(&[g, g, g, 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for chunk in src.chunks_exact(2) {
                rgba.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
        }
        png::ColorType::Indexed => {
            return Err(MediaError::DecodeFailed(
                "Unexpected unexpanded indexed PNG".into(),
            ));
        }
    }

    SourceMedia::from_rgba(info.width, info.height, rgba)
}

/// Encode a sequence of RGBA frames (`delay_cs` in centiseconds, i.e., 1/100 sec) into an animated GIF.
pub fn encode_gif(width: u16, height: u16, frames: &[(&[u8], u16)]) -> Result<Vec<u8>, MediaError> {
    if width == 0 || height == 0 || frames.is_empty() {
        return Err(MediaError::InvalidDimensions);
    }
    let mut out = Vec::new();
    {
        let mut encoder = Encoder::new(&mut out, width, height, &[])
            .map_err(|e| MediaError::EncodeFailed(e.to_string()))?;
        encoder
            .set_repeat(Repeat::Infinite)
            .map_err(|e| MediaError::EncodeFailed(e.to_string()))?;

        let mut scratch = vec![0u8; usize::from(width) * usize::from(height) * 4];
        for (rgba, delay_cs) in frames {
            if rgba.len() != scratch.len() {
                return Err(MediaError::InvalidDimensions);
            }
            scratch.copy_from_slice(rgba);
            // Speed 12 balances quality and brisk WASM export latency.
            let mut gif_frame = Frame::from_rgba_speed(width, height, &mut scratch, 12);
            gif_frame.delay = (*delay_cs).max(2);
            encoder
                .write_frame(&gif_frame)
                .map_err(|e| MediaError::EncodeFailed(e.to_string()))?;
        }
    }
    Ok(out)
}

fn compute_scaled_dims(width: u32, height: u32, max_dim: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= max_dim {
        return (width, height);
    }
    let scale = f64::from(max_dim) / f64::from(longest);
    let new_w = ((f64::from(width) * scale).round() as u32).max(1);
    let new_h = ((f64::from(height) * scale).round() as u32).max(1);
    (new_w, new_h)
}

fn downscale_if_needed(
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    max_dim: u32,
) -> (u32, u32, Vec<u8>) {
    let (new_w, new_h) = compute_scaled_dims(width, height, max_dim);
    if new_w == width && new_h == height {
        return (width, height, rgba);
    }
    let scaled = resize_rgba_bilinear(&rgba, width, height, new_w, new_h);
    (new_w, new_h, scaled)
}

/// Bilinear RGBA resize used for both source downscaling and GIF export downscaling.
pub fn resize_rgba_bilinear(src: &[u8], src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Vec<u8> {
    let mut dst = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;

    let scale_x = src_w as f32 / dst_w as f32;
    let scale_y = src_h as f32 / dst_h as f32;

    for y in 0..dh {
        let sy = ((y as f32 + 0.5) * scale_y - 0.5).clamp(0.0, (sh - 1) as f32);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = sy - y0 as f32;

        for x in 0..dw {
            let sx = ((x as f32 + 0.5) * scale_x - 0.5).clamp(0.0, (sw - 1) as f32);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = sx - x0 as f32;

            let i00 = (y0 * sw + x0) * 4;
            let i10 = (y0 * sw + x1) * 4;
            let i01 = (y1 * sw + x0) * 4;
            let i11 = (y1 * sw + x1) * 4;

            let out_idx = (y * dw + x) * 4;
            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;

            for c in 0..4 {
                let v = f32::from(src[i00 + c]) * w00
                    + f32::from(src[i10 + c]) * w10
                    + f32::from(src[i01 + c]) * w01
                    + f32::from(src[i11 + c]) * w11;
                dst[out_idx + c] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    dst
}
