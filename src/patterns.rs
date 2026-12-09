//! Built-in 1970s Kodalith light-table test artwork generators so users can
//! immediately explore Scanimate and Rutt/Etra synthesis before uploading media.

use crate::media::SourceMedia;

/// Built-in studio light-table artwork cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum TestPattern {
    /// 1970s broadcast emblem + "SCANIMATE" logo card.
    DolphinBadge = 0,
    /// Four stacked horizontal bands ideal for Raster Sectioning.
    StackedTitle = 1,
    /// High-contrast geometric CRT calibration target.
    CalibrationGrid = 2,
    /// Concentric topographic wave rings + star for Rutt/Etra relief.
    WaveRings = 3,
}

impl TestPattern {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::StackedTitle,
            2 => Self::CalibrationGrid,
            3 => Self::WaveRings,
            _ => Self::DolphinBadge,
        }
    }
}

/// Generate a crisp 512x384 (4:3 broadcast ratio) test artwork `SourceMedia`.
pub fn generate_test_pattern(pattern: TestPattern) -> SourceMedia {
    let width = 512u32;
    let height = 384u32;
    let mut rgba = vec![0u8; (width * height * 4) as usize];

    // Fill alpha = 255, background black
    for px in rgba.chunks_exact_mut(4) {
        px[3] = 255;
    }

    match pattern {
        TestPattern::DolphinBadge => draw_dolphin_badge(&mut rgba, width, height),
        TestPattern::StackedTitle => draw_stacked_title(&mut rgba, width, height),
        TestPattern::CalibrationGrid => draw_calibration_grid(&mut rgba, width, height),
        TestPattern::WaveRings => draw_wave_rings(&mut rgba, width, height),
    }

    SourceMedia::from_rgba(width, height, rgba).expect("valid built-in test pattern dimensions")
}

fn draw_dolphin_badge(rgba: &mut [u8], w: u32, h: u32) {
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.43;

    // Concentric 70s broadcast sun-disc & horizontal stripes
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let r = (dx * dx + dy * dy).sqrt();

            let mut v = 0.0f32;
            // Outer ring
            if (r - 116.0).abs() < 6.5 {
                v = v.max(0.82);
            }
            if (r - 98.0).abs() < 3.5 {
                v = v.max(0.58);
            }
            // Inner glowing disc sliced by classic 70s retro-futurist horizontal bars
            if r < 86.0 {
                let radial = 1.0 - (r / 86.0) * 0.55;
                let stripe = if dy > 10.0 {
                    let band = ((dy - 10.0) / 14.0).fract();
                    if band < 0.62 { 1.0 } else { 0.12 }
                } else {
                    1.0
                };
                v = v.max(radial * stripe);
            }
            // Stylized arcing ribbon wave across the disc
            let wave_y = cy + 28.0 + (dx * 0.032).sin() * 22.0 - (dx * dx) * 0.00055;
            let dist_wave = (y as f32 - wave_y).abs();
            if dx.abs() < 175.0 && dist_wave < 9.0 {
                let t = 1.0 - dist_wave / 9.0;
                v = v.max(0.45 + 0.55 * t);
            }

            if v > 0.01 {
                // Multi-level grayscale so the analog colorizer creates lush bands
                let g = (v.clamp(0.0, 1.0) * 255.0) as u8;
                set_px_max(
                    rgba,
                    w,
                    x,
                    y,
                    [g, (g as f32 * 0.92) as u8, (g as f32 * 0.78) as u8],
                );
            }
        }
    }

    // Bold "SCANIMATE" title across the lower third
    draw_text_centered(rgba, w, h, "SCANIMATE", 304, 7, 255);
    draw_text_centered(rgba, w, h, "ANALOG VIDEO SYNTH", 352, 3, 175);
}

fn draw_stacked_title(rgba: &mut [u8], w: u32, h: u32) {
    // 4 clean horizontal broadcast bands designed for 4-section Raster Sectioning
    let lines = [
        ("SCANIMATE", 46, 7, 250u8, 0.35f32),
        ("PLASTIC", 136, 7, 215u8, 0.55f32),
        ("RASTER", 226, 7, 185u8, 0.75f32),
        ("SYNTH", 316, 7, 245u8, 0.92f32),
    ];

    for (idx, &(text, y_center, scale, brightness, bar_luma)) in lines.iter().enumerate() {
        // Subtle framing bar behind each band
        let y0 = (idx as u32) * (h / 4) + 12;
        let y1 = ((idx as u32) + 1) * (h / 4) - 12;
        let bar_val = (bar_luma * 95.0) as u8;
        for y in y0..y1 {
            for x in 28..(w - 28) {
                let is_border = y < y0 + 3 || y >= y1 - 3 || x < 31 || x >= w - 31;
                if is_border {
                    set_px_max(rgba, w, x, y, [bar_val + 65, bar_val + 55, bar_val + 40]);
                } else if (x + y) % 12 < 2 {
                    set_px_max(rgba, w, x, y, [bar_val / 2, bar_val / 2, bar_val / 2]);
                }
            }
        }
        draw_text_centered(rgba, w, h, text, y_center, scale, brightness);
    }
}

fn draw_calibration_grid(rgba: &mut [u8], w: u32, h: u32) {
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    for y in 0..h {
        for x in 0..w {
            let mut v = 0.0f32;
            // Grid lines every 32px
            if x % 32 < 2 || y % 32 < 2 {
                v = v.max(0.42);
            }
            // Center crosshairs
            if (x as f32 - cx).abs() < 2.5 || (y as f32 - cy).abs() < 2.5 {
                v = v.max(0.88);
            }
            // Concentric rings
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let r = (dx * dx + dy * dy).sqrt();
            for &rad in &[48.0f32, 96.0, 144.0, 174.0] {
                let d = (r - rad).abs();
                if d < 3.5 {
                    v = v.max(1.0 - d / 3.5);
                }
            }
            // Corner fiducial blocks
            let in_corner_x = (24..72).contains(&x) || (w - 72..w - 24).contains(&x);
            let in_corner_y = (24..72).contains(&y) || (h - 72..h - 24).contains(&y);
            if in_corner_x && in_corner_y {
                v = v.max(0.68);
            }
            if v > 0.01 {
                let g = (v.clamp(0.0, 1.0) * 255.0) as u8;
                set_px_max(rgba, w, x, y, [g, g, g]);
            }
        }
    }
    draw_text_centered(rgba, w, h, "TEST 4:3", 192, 4, 255);
}

fn draw_wave_rings(rgba: &mut [u8], w: u32, h: u32) {
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    for y in 0..h {
        for x in 0..w {
            let nx = (x as f32 - cx) / (w as f32 * 0.42);
            let ny = (y as f32 - cy) / (h as f32 * 0.42);
            let r = (nx * nx + ny * ny).sqrt();
            let angle = ny.atan2(nx);

            let rings = ((r * 14.0).cos() * 0.5 + 0.5) * (-r * 0.9).exp();
            let star = ((angle * 6.0).cos() * 0.5 + 0.5) * (-((r - 0.55) * 4.5).powi(2)).exp();
            let peak = (-r * r * 5.0).exp();
            let v = (rings * 0.72 + star * 0.55 + peak * 0.95).clamp(0.0, 1.0);
            if v > 0.02 {
                let g = (v * 255.0) as u8;
                set_px_max(rgba, w, x, y, [g, g, g]);
            }
        }
    }
}

fn set_px_max(rgba: &mut [u8], w: u32, x: u32, y: u32, rgb: [u8; 3]) {
    let idx = ((y * w + x) * 4) as usize;
    if idx + 3 < rgba.len() {
        rgba[idx] = rgba[idx].max(rgb[0]);
        rgba[idx + 1] = rgba[idx + 1].max(rgb[1]);
        rgba[idx + 2] = rgba[idx + 2].max(rgb[2]);
        rgba[idx + 3] = 255;
    }
}

/// Minimal 5x7 uppercase bitmap font for clean self-contained Kodalith test cards.
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0E],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x12, 0x12, 0x12, 0x1F, 0x02, 0x02, 0x02],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        _ => [0x00; 7],
    }
}

fn draw_text_centered(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    text: &str,
    center_y: u32,
    scale: u32,
    brightness: u8,
) {
    let char_count = text.chars().count() as u32;
    if char_count == 0 {
        return;
    }
    let char_w = 6 * scale;
    let total_w = char_count * char_w - scale;
    let total_h = 7 * scale;
    let start_x = w.saturating_sub(total_w) / 2;
    let start_y = center_y.saturating_sub(total_h / 2);

    for (ci, ch) in text.chars().enumerate() {
        let rows = glyph_5x7(ch.to_ascii_uppercase());
        let ox = start_x + (ci as u32) * char_w;
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                if (bits >> (4 - rx)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = ox + rx * scale + sx;
                            let py = start_y + (ry as u32) * scale + sy;
                            if px < w && py < h {
                                // Slight vertical bevel inside glyph for rich colorizer bands
                                let shade = 0.72 + 0.28 * (1.0 - (ry as f32 / 6.0));
                                let v = (f32::from(brightness) * shade) as u8;
                                set_px_max(rgba, w, px, py, [v, v, v]);
                            }
                        }
                    }
                }
            }
        }
    }
}
