//! Analog Colorizer module: maps monochrome scan-processed luminance levels
//! onto hyper-saturated 1970s broadcast video chroma bands.

use crate::params::{ColorizerMode, ScanimateParams};

/// Map luminance `luma` (`0.0..=1.0`) and original RGB (`0.0..=1.0`) through the analog colorizer.
#[inline]
pub fn apply_colorizer(
    luma: f32,
    src_rgb: [f32; 3],
    time: f32,
    params: &ScanimateParams,
) -> [f32; 3] {
    if params.colorizer_mode == ColorizerMode::Original || params.colorizer_mix <= 0.001 {
        return src_rgb;
    }

    let l = luma.clamp(0.0, 1.0);
    // Keep very dark background black so CRT blanking stays crisp
    let mask = smoothstep(0.02, 0.12, l);
    if mask <= 0.0001 {
        return [
            src_rgb[0] * (1.0 - params.colorizer_mix),
            src_rgb[1] * (1.0 - params.colorizer_mix),
            src_rgb[2] * (1.0 - params.colorizer_mix),
        ];
    }

    let phase = params.colorizer_phase + time * params.colorizer_cycle_speed;
    let colorized = match params.colorizer_mode {
        ColorizerMode::Original => src_rgb,
        ColorizerMode::Dolphin70s => {
            const STOPS: [[f32; 3]; 5] = [
                [0.06, 0.05, 0.32], // Deep broadcast cobalt
                [0.88, 0.10, 0.56], // Electric magenta
                [1.00, 0.42, 0.06], // Tangerine neon
                [1.00, 0.86, 0.20], // Broadcast gold
                [1.00, 0.98, 0.90], // Hot phosphor white
            ];
            let shifted = wrap_band(l, phase);
            sample_gradient_5(&STOPS, shifted)
        }
        ColorizerMode::ElectricNeon => {
            const STOPS: [[f32; 3]; 5] = [
                [0.08, 0.02, 0.36], // Indigo
                [0.00, 0.88, 0.98], // Electric cyan
                [1.00, 0.14, 0.72], // Hot pink
                [0.98, 0.96, 0.24], // Acid yellow
                [1.00, 1.00, 1.00], // Peak white
            ];
            let shifted = wrap_band(l, phase);
            sample_gradient_5(&STOPS, shifted)
        }
        ColorizerMode::PhosphorP31 => {
            // Classic Rutt/Etra P31 oscilloscope green phosphor with hot bloom core
            let g = l.powf(0.75);
            let core = (l - 0.65).max(0.0) * 2.2;
            [
                (0.08 * g + core * 0.75).min(1.0),
                (1.05 * g + core * 0.25).min(1.0),
                (0.28 * g + core * 0.70).min(1.0),
            ]
        }
        ColorizerMode::PhosphorAmber => {
            let a = l.powf(0.78);
            let core = (l - 0.7).max(0.0) * 2.4;
            [
                (1.08 * a + core * 0.2).min(1.0),
                (0.64 * a + core * 0.65).min(1.0),
                (0.08 * a + core * 0.8).min(1.0),
            ]
        }
        ColorizerMode::RainbowCycle => {
            // Analog NTSC chroma phase sweep mapped across luminance
            let hue = (l * 1.35 + phase).rem_euclid(1.0);
            let sat = 0.92 - 0.35 * l.powf(3.0);
            let val = (0.35 + 0.75 * l).min(1.0);
            hsv_to_rgb(hue, sat, val)
        }
        ColorizerMode::Custom => {
            let stops = [
                rgb_u8_to_f32(params.colorizer_bands[0]),
                rgb_u8_to_f32(params.colorizer_bands[1]),
                rgb_u8_to_f32(params.colorizer_bands[2]),
                rgb_u8_to_f32(params.colorizer_bands[3]),
            ];
            let shifted = wrap_band(l, phase);
            sample_gradient_4(&stops, shifted)
        }
    };

    // Scale by luminance envelope so shadows stay dark and highlights glow
    let intensity = mask * (0.28 + 0.78 * l);
    let col = [
        (colorized[0] * intensity).min(1.0),
        (colorized[1] * intensity).min(1.0),
        (colorized[2] * intensity).min(1.0),
    ];

    let mix = params.colorizer_mix.clamp(0.0, 1.0);
    [
        src_rgb[0] * (1.0 - mix) + col[0] * mix,
        src_rgb[1] * (1.0 - mix) + col[1] * mix,
        src_rgb[2] * (1.0 - mix) + col[2] * mix,
    ]
}

#[inline]
fn wrap_band(luma: f32, phase: f32) -> f32 {
    if phase.abs() < 1e-4 {
        luma
    } else {
        // Triangle ping-pong wrap so cycling bands glide smoothly without hard seams
        let p = (luma + phase).rem_euclid(2.0);
        if p <= 1.0 { p } else { 2.0 - p }
    }
}

#[inline]
fn rgb_u8_to_f32(c: [u8; 3]) -> [f32; 3] {
    [
        f32::from(c[0]) / 255.0,
        f32::from(c[1]) / 255.0,
        f32::from(c[2]) / 255.0,
    ]
}

#[inline]
fn sample_gradient_4(stops: &[[f32; 3]; 4], t: f32) -> [f32; 3] {
    let scaled = t.clamp(0.0, 1.0) * 3.0;
    let idx = (scaled.floor() as usize).min(2);
    let f = scaled - idx as f32;
    lerp_rgb(stops[idx], stops[idx + 1], f)
}

#[inline]
fn sample_gradient_5(stops: &[[f32; 3]; 5], t: f32) -> [f32; 3] {
    let scaled = t.clamp(0.0, 1.0) * 4.0;
    let idx = (scaled.floor() as usize).min(3);
    let f = scaled - idx as f32;
    lerp_rgb(stops[idx], stops[idx + 1], f)
}

#[inline]
fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h6 = h * 6.0;
    let i = h6.floor() as i32;
    let f = h6 - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    match i.rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}
