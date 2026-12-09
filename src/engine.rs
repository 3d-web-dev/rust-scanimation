//! Real-time analog scan-processing engine implementing both:
//! - **Scanimate** continuous CRT raster deflection, oscillator patching, raster sectioning,
//!   crawl/ramp generators, and luminance colorizer.
//! - **Rutt/Etra** discrete scanline displacement ("Vasulka effect") with 3D perspective projection.

use std::f32::consts::PI;

use crate::colorizer::apply_colorizer;
use crate::media::{MediaError, SourceMedia, encode_gif, resize_rgba_bilinear};
use crate::params::{
    EdgeMode, OscTarget, Oscillator, PresetId, RampMode, RenderMode, ScanimateParams,
};
use crate::patterns::{TestPattern, generate_test_pattern};

#[derive(Debug, Clone, PartialEq)]
struct PreprocKey {
    frame_idx: usize,
    gain_bits: u32,
    contrast_bits: u32,
    threshold_bits: u32,
    edge_bits: u32,
    invert: bool,
}

/// Complete stateful analog scan processor ready for 60 FPS WASM or native rendering.
pub struct ScanimateEngine {
    width: u32,
    height: u32,
    params: ScanimateParams,
    source: SourceMedia,

    // Playback & analog time state
    time: f32,
    gif_elapsed_ms: f64,
    manual_frame: Option<usize>,
    ramp_trigger_time: f32,

    // Cached Vidicon pre-processed frame
    preproc_key: Option<PreprocKey>,
    preproc_luma: Vec<f32>,
    preproc_rgb: Vec<[f32; 3]>,

    // Reusable zero-allocation render buffers
    frame_rgb: Vec<[f32; 3]>,
    phosphor_rgb: Vec<[f32; 3]>,
    bloom_a: Vec<[f32; 3]>,
    bloom_b: Vec<[f32; 3]>,
    output_rgba: Vec<u8>,
}

impl ScanimateEngine {
    /// Create a new scan processor at the given CRT output dimensions (e.g. 640x480).
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.clamp(160, 1280);
        let h = height.clamp(120, 960);
        let px_count = (w as usize) * (h as usize);
        let half_count = ((w as usize) / 2).max(1) * ((h as usize) / 2).max(1);
        let source = generate_test_pattern(TestPattern::DolphinBadge);

        let mut engine = Self {
            width: w,
            height: h,
            params: ScanimateParams::default(),
            source,
            time: 0.0,
            gif_elapsed_ms: 0.0,
            manual_frame: None,
            ramp_trigger_time: 0.0,
            preproc_key: None,
            preproc_luma: Vec::new(),
            preproc_rgb: Vec::new(),
            frame_rgb: vec![[0.0; 3]; px_count],
            phosphor_rgb: vec![[0.0; 3]; px_count],
            bloom_a: vec![[0.0; 3]; half_count],
            bloom_b: vec![[0.0; 3]; half_count],
            output_rgba: vec![0u8; px_count * 4],
        };
        engine.ensure_preprocessed(0);
        engine
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn params(&self) -> &ScanimateParams {
        &self.params
    }

    pub fn params_mut(&mut self) -> &mut ScanimateParams {
        &mut self.params
    }

    pub fn set_params(&mut self, params: ScanimateParams) {
        self.params = params;
    }

    pub fn apply_preset(&mut self, preset: PresetId) {
        self.params = ScanimateParams::preset(preset);
        self.clear_phosphor();
        self.trigger_ramp();
    }

    pub fn resize_output(&mut self, width: u32, height: u32) {
        let w = width.clamp(160, 1280);
        let h = height.clamp(120, 960);
        if w == self.width && h == self.height {
            return;
        }
        self.width = w;
        self.height = h;
        let px_count = (w as usize) * (h as usize);
        let half_count = ((w as usize) / 2).max(1) * ((h as usize) / 2).max(1);
        self.frame_rgb = vec![[0.0; 3]; px_count];
        self.phosphor_rgb = vec![[0.0; 3]; px_count];
        self.bloom_a = vec![[0.0; 3]; half_count];
        self.bloom_b = vec![[0.0; 3]; half_count];
        self.output_rgba = vec![0u8; px_count * 4];
    }

    pub fn load_media(&mut self, media: SourceMedia) {
        self.source = media;
        self.gif_elapsed_ms = 0.0;
        self.manual_frame = None;
        self.preproc_key = None;
        self.clear_phosphor();
        self.ensure_preprocessed(0);
    }

    pub fn load_test_pattern(&mut self, pattern: TestPattern) {
        self.load_media(generate_test_pattern(pattern));
    }

    pub fn source_width(&self) -> u32 {
        self.source.width
    }

    pub fn source_height(&self) -> u32 {
        self.source.height
    }

    pub fn source_frame_count(&self) -> usize {
        self.source.frame_count()
    }

    pub fn source_duration_ms(&self) -> u32 {
        self.source.total_duration_ms
    }

    pub fn active_source_frame(&self) -> usize {
        match self.manual_frame {
            Some(idx) => idx.min(self.source.frame_count().saturating_sub(1)),
            None => self.source.frame_index_at(self.gif_elapsed_ms),
        }
    }

    /// Pin source GIF to a specific frame (pass `None` to resume automatic playback).
    pub fn set_manual_frame(&mut self, frame: Option<usize>) {
        self.manual_frame = frame.map(|i| i.min(self.source.frame_count().saturating_sub(1)));
    }

    pub fn trigger_ramp(&mut self) {
        self.ramp_trigger_time = self.time;
    }

    pub fn clear_phosphor(&mut self) {
        self.phosphor_rgb.fill([0.0; 3]);
    }

    pub fn time(&self) -> f32 {
        self.time
    }

    pub fn set_time(&mut self, time: f32) {
        self.time = time;
    }

    pub fn output_rgba(&self) -> &[u8] {
        &self.output_rgba
    }

    /// Advance internal analog clocks by `dt_sec` and render one CRT frame.
    pub fn step_and_render(&mut self, dt_sec: f32) -> &[u8] {
        let dt = dt_sec.clamp(0.0, 0.2);
        self.time += dt;
        if self.manual_frame.is_none() && self.source.frame_count() > 1 {
            self.gif_elapsed_ms +=
                f64::from(dt) * 1000.0 * f64::from(self.params.gif_speed.max(0.0));
        }
        self.render_current()
    }

    /// Render the current state without advancing clocks (useful when scrubbing or paused).
    pub fn render_current(&mut self) -> &[u8] {
        let frame_idx = self.active_source_frame();
        self.ensure_preprocessed(frame_idx);

        self.frame_rgb.fill([0.0; 3]);

        match self.params.render_mode {
            RenderMode::Scanimate => self.render_scanimate_raster(),
            RenderMode::RuttEtra => self.render_rutt_etra_scanlines(1.0),
            RenderMode::Hybrid => {
                self.render_scanimate_raster();
                // Slightly dim raster underlayer so glowing Rutt/Etra lines pop
                for px in &mut self.frame_rgb {
                    px[0] *= 0.62;
                    px[1] *= 0.62;
                    px[2] *= 0.62;
                }
                self.render_rutt_etra_scanlines(0.95);
            }
        }

        self.apply_crt_postprocess();
        &self.output_rgba
    }

    /// Export a looping animated GIF of the Scanimated output at `(export_w, export_h)`.
    pub fn export_animated_gif(
        &mut self,
        export_w: u16,
        export_h: u16,
        frame_count: u32,
        fps: u32,
    ) -> Result<Vec<u8>, MediaError> {
        let count = frame_count.clamp(4, 150);
        let fps = fps.clamp(5, 30);
        let dt = 1.0 / fps as f32;
        let delay_cs = ((100.0 / fps as f32).round() as u16).max(3);

        // Preserve live state so exporting doesn't disrupt the user's running console
        let saved_time = self.time;
        let saved_gif_ms = self.gif_elapsed_ms;
        let saved_ramp_trigger = self.ramp_trigger_time;
        let saved_phosphor = self.phosphor_rgb.clone();

        self.clear_phosphor();
        self.ramp_trigger_time = self.time;

        // Warm up phosphor trails so frame 0 has rich trailing continuity
        let warmup = if self.params.persistence > 0.05 { 6 } else { 0 };
        for _ in 0..warmup {
            self.step_and_render(dt);
        }

        let mut captured: Vec<Vec<u8>> = Vec::with_capacity(count as usize);
        let ew = u32::from(export_w);
        let eh = u32::from(export_h);
        let cur_w = self.width;
        let cur_h = self.height;
        for _ in 0..count {
            let rgba = self.step_and_render(dt);
            if ew == cur_w && eh == cur_h {
                captured.push(rgba.to_vec());
            } else {
                captured.push(resize_rgba_bilinear(rgba, cur_w, cur_h, ew, eh));
            }
        }

        // Restore live state
        self.time = saved_time;
        self.gif_elapsed_ms = saved_gif_ms;
        self.ramp_trigger_time = saved_ramp_trigger;
        self.phosphor_rgb = saved_phosphor;

        let refs: Vec<(&[u8], u16)> = captured
            .iter()
            .map(|buf| (buf.as_slice(), delay_cs))
            .collect();
        encode_gif(export_w, export_h, &refs)
    }

    fn ramp_value(&self) -> f32 {
        match self.params.ramp_mode {
            RampMode::Off => 0.0,
            RampMode::Loop => {
                let p = (self.time - self.ramp_trigger_time) * self.params.ramp_speed;
                p.rem_euclid(1.0)
            }
            RampMode::PingPong => {
                let p =
                    ((self.time - self.ramp_trigger_time) * self.params.ramp_speed).rem_euclid(2.0);
                if p <= 1.0 { p } else { 2.0 - p }
            }
            RampMode::OneShot => {
                ((self.time - self.ramp_trigger_time) * self.params.ramp_speed).clamp(0.0, 1.0)
            }
        }
    }

    fn ensure_preprocessed(&mut self, frame_idx: usize) {
        let key = PreprocKey {
            frame_idx,
            gain_bits: self.params.input_gain.to_bits(),
            contrast_bits: self.params.input_contrast.to_bits(),
            threshold_bits: self.params.input_threshold.to_bits(),
            edge_bits: self.params.input_edge_mix.to_bits(),
            invert: self.params.input_invert,
        };
        if self.preproc_key.as_ref() == Some(&key) {
            return;
        }

        let sw = self.source.width as usize;
        let sh = self.source.height as usize;
        let total = sw * sh;
        let src_rgba = &self.source.frames[frame_idx].rgba;

        if self.preproc_luma.len() != total {
            self.preproc_luma.resize(total, 0.0);
            self.preproc_rgb.resize(total, [0.0; 3]);
        }

        let gain = self.params.input_gain;
        let contrast = self.params.input_contrast;
        let threshold = self.params.input_threshold;
        let invert = self.params.input_invert;

        for i in 0..total {
            let base = i * 4;
            let a = f32::from(src_rgba[base + 3]) / 255.0;
            let mut r = (f32::from(src_rgba[base]) / 255.0) * a;
            let mut g = (f32::from(src_rgba[base + 1]) / 255.0) * a;
            let mut b = (f32::from(src_rgba[base + 2]) / 255.0) * a;

            if invert {
                r = 1.0 - r;
                g = 1.0 - g;
                b = 1.0 - b;
            }

            r = (((r - 0.5) * contrast + 0.5) * gain).clamp(0.0, 1.0);
            g = (((g - 0.5) * contrast + 0.5) * gain).clamp(0.0, 1.0);
            b = (((b - 0.5) * contrast + 0.5) * gain).clamp(0.0, 1.0);

            let mut luma = 0.299 * r + 0.587 * g + 0.114 * b;
            if threshold > 0.01 {
                // Soft Kodalith high-contrast silhouette curve
                let edge_w = 0.06;
                let t = ((luma - threshold) / edge_w + 0.5).clamp(0.0, 1.0);
                let k = t * t * (3.0 - 2.0 * t);
                let scale = if luma > 0.001 { k / luma } else { 0.0 };
                luma = k;
                r = (r * scale).clamp(0.0, 1.0);
                g = (g * scale).clamp(0.0, 1.0);
                b = (b * scale).clamp(0.0, 1.0);
            }

            self.preproc_luma[i] = luma;
            self.preproc_rgb[i] = [r, g, b];
        }

        // Optional Vidicon Sobel edge/outline enhancement (classic glowing Scanimate contour)
        let edge_mix = self.params.input_edge_mix;
        if edge_mix > 0.01 && sw >= 3 && sh >= 3 {
            let base_luma = self.preproc_luma.clone();
            for y in 1..(sh - 1) {
                for x in 1..(sw - 1) {
                    let tl = base_luma[(y - 1) * sw + (x - 1)];
                    let tc = base_luma[(y - 1) * sw + x];
                    let tr = base_luma[(y - 1) * sw + (x + 1)];
                    let ml = base_luma[y * sw + (x - 1)];
                    let mr = base_luma[y * sw + (x + 1)];
                    let bl = base_luma[(y + 1) * sw + (x - 1)];
                    let bc = base_luma[(y + 1) * sw + x];
                    let br = base_luma[(y + 1) * sw + (x + 1)];

                    let gx = -tl - 2.0 * ml - bl + tr + 2.0 * mr + br;
                    let gy = -tl - 2.0 * tc - tr + bl + 2.0 * bc + br;
                    let mag = (gx * gx + gy * gy).sqrt().clamp(0.0, 1.0);

                    let idx = y * sw + x;
                    let blended_l = (base_luma[idx] * (1.0 - edge_mix)
                        + mag * (0.35 + edge_mix * 1.15))
                        .clamp(0.0, 1.0);
                    self.preproc_luma[idx] = blended_l;
                    let boost = mag * edge_mix;
                    let rgb = &mut self.preproc_rgb[idx];
                    rgb[0] = (rgb[0] * (1.0 - edge_mix * 0.65) + boost).clamp(0.0, 1.0);
                    rgb[1] = (rgb[1] * (1.0 - edge_mix * 0.65) + boost).clamp(0.0, 1.0);
                    rgb[2] = (rgb[2] * (1.0 - edge_mix * 0.65) + boost).clamp(0.0, 1.0);
                }
            }
        }

        self.preproc_key = Some(key);
    }

    /// Continuous Scanimate CRT deflection pipeline (inverse raster mapping).
    fn render_scanimate_raster(&mut self) {
        let w = self.width as usize;
        let h = self.height as usize;
        let inv_w = 2.0 / self.width as f32;
        let inv_h = 2.0 / self.height as f32;
        let out_aspect = self.width as f32 / self.height as f32;
        let src_aspect = self.source.width as f32 / self.source.height as f32;
        let aspect_fit_x = if src_aspect >= out_aspect {
            1.0
        } else {
            out_aspect / src_aspect
        };
        let aspect_fit_y = if src_aspect >= out_aspect {
            src_aspect / out_aspect
        } else {
            1.0
        };

        let p = self.params.clone();
        let time = self.time;
        let ramp = self.ramp_value();

        // Combine manual 3D angles with automated ramp tumble
        let pitch = p.tilt_x * (PI / 180.0);
        let yaw = p.tilt_y * (PI / 180.0) + p.auto_spin_y * time * std::f32::consts::TAU;
        let roll = p.rot_z * (PI / 180.0);

        let (sp, cp) = pitch.sin_cos();
        let (sy, cy) = yaw.sin_cos();
        let (sr, cr) = roll.sin_cos();

        // Build rotation matrix R = Rz * Ry * Rx (columns are transformed plane axes + normal)
        let r00 = cr * cy;
        let r01 = cr * sy * sp - sr * cp;
        let r02 = cr * sy * cp + sr * sp;
        let r10 = sr * cy;
        let r11 = sr * sy * sp + cr * cp;
        let r12 = sr * sy * cp - cr * sp;
        let r20 = -sy;
        let r21 = cy * sp;
        let r22 = cy * cp;

        let cam_dist = 2.6 - p.perspective.clamp(0.0, 1.5) * 1.05;
        let zoom_factor = (1.0 + p.auto_zoom * (ramp * 2.0 - 1.0)).max(0.2);
        let inv_size_x = 1.0 / (p.size_x * zoom_factor).max(0.08);
        let inv_size_y = 1.0 / (p.size_y * zoom_factor).max(0.08);

        let crawl_off_x = p.crawl_x * ramp * 2.0;
        let crawl_off_y = p.crawl_y * ramp * 2.0;
        let sections = p.sections.clamp(1, 5);
        let sec_f = sections as f32;
        let chroma_shift = p.chroma_aberration * 0.018;
        let luma_micro_y = p.luma_disp_y * 0.25;
        let luma_micro_x = p.luma_disp_x * 0.25;

        for py in 0..h {
            let ny_raw = (py as f32 + 0.5) * inv_h - 1.0;
            // Subtle CRT scanline grille modulation
            let grille = if p.scanline_grille > 0.001 {
                let wave = ((py as f32) * PI).sin().abs();
                1.0 - p.scanline_grille * (1.0 - wave)
            } else {
                1.0
            };

            for px in 0..w {
                let nx_raw = (px as f32 + 0.5) * inv_w - 1.0;

                // 1. Magnetic CRT barrel / pincushion lens distortion
                let (sx, sy_screen) = if p.barrel.abs() > 0.001 {
                    let r2 = nx_raw * nx_raw + ny_raw * ny_raw;
                    let k = 1.0 + p.barrel * r2;
                    (nx_raw * k, ny_raw * k)
                } else {
                    (nx_raw, ny_raw)
                };

                // 2. Ray-plane intersection for true 3D tilt/tumble perspective
                // Camera at (0, 0, -cam_dist), ray dir (sx, sy_screen, cam_dist)
                // Plane passes through origin with normal n = (r02, r12, r22)
                let denom = sx * r02 + sy_screen * r12 + cam_dist * r22;
                if denom.abs() < 0.05 {
                    continue;
                }
                let t_hit = (cam_dist * r22) / denom;
                if t_hit <= 0.05 {
                    continue;
                }
                let hx = sx * t_hit;
                let hy = sy_screen * t_hit;
                let hz = cam_dist * (t_hit - 1.0);

                // Project hit point onto plane's local X/Y axes (transpose of R)
                let mut u = hx * r00 + hy * r10 + hz * r20;
                let mut v = hx * r01 + hy * r11 + hz * r21;

                // 3. Keystone / taper & analog shear
                if p.keystone.abs() > 0.001 {
                    let denom_k = (1.0 + p.keystone * v).max(0.25);
                    u /= denom_k;
                }
                let sh_u = u + p.shear_x * v;
                let sh_v = v + p.shear_y * u;
                u = sh_u;
                v = sh_v;

                // 4. Bias (position), crawl, and gain (size)
                u = (u - p.pos_x - crawl_off_x) * inv_size_x;
                v = (v - p.pos_y - crawl_off_y) * inv_size_y;

                // 5. Raster Sectioning (independent horizontal slice transforms)
                let mut sec_phase = 0.0f32;
                if sections > 1 {
                    let norm_y = (v * 0.5 + 0.5).clamp(0.0, 0.9999);
                    let sec_idx = (norm_y * sec_f).floor();
                    let centered_idx = sec_idx - (sec_f - 1.0) * 0.5;
                    let dir = if (sec_idx as i32) % 2 == 0 { 1.0 } else { -1.0 };

                    // Alternating horizontal swing
                    let swing = (time * p.section_speed * std::f32::consts::TAU
                        + sec_idx * p.section_phase * std::f32::consts::TAU)
                        .sin()
                        * p.section_swing
                        * dir;
                    u -= swing;

                    // Vertical slice spread / explosion
                    v -= centered_idx * p.section_spread;

                    // Per-slice twist rotation around slice center
                    if p.section_twist.abs() > 0.01 {
                        let slice_cy = ((sec_idx + 0.5) / sec_f) * 2.0 - 1.0;
                        let ang = centered_idx * p.section_twist * (PI / 180.0);
                        let (sa, ca) = ang.sin_cos();
                        let du = u;
                        let dv = v - slice_cy;
                        u = du * ca - dv * sa;
                        v = du * sa + dv * ca + slice_cy;
                    }
                    sec_phase = sec_idx * p.section_phase;
                }

                // 6. Phase-locked deflection oscillators A & B
                let mut z_mod = 1.0f32;
                apply_oscillator_inverse(&p.osc_a, time, sec_phase, &mut u, &mut v, &mut z_mod);
                apply_oscillator_inverse(&p.osc_b, time, sec_phase, &mut u, &mut v, &mut z_mod);

                // Aspect ratio fit to source artwork
                u *= aspect_fit_x;
                v *= aspect_fit_y;

                // Map [-1, 1] -> [0, 1] texture UV
                let mut tu = u * 0.5 + 0.5;
                let mut tv = v * 0.5 + 0.5;

                // Optional subtle luma-driven deflection even in continuous Scanimate mode
                if luma_micro_y.abs() > 0.002 || luma_micro_x.abs() > 0.002 {
                    if let Some((l_probe, _)) = self.sample_source(tu, tv, p.edge_mode) {
                        tv += l_probe * luma_micro_y;
                        tu += l_probe * luma_micro_x;
                    }
                }

                // 7. Sample source (+ optional NTSC chromatic aberration fringing)
                let Some((luma, mut rgb)) = self.sample_source(tu, tv, p.edge_mode) else {
                    continue;
                };

                if chroma_shift > 0.0005 {
                    let r_sample = self
                        .sample_source(tu - chroma_shift, tv, p.edge_mode)
                        .map(|(_, c)| c[0])
                        .unwrap_or(0.0);
                    let b_sample = self
                        .sample_source(tu + chroma_shift, tv, p.edge_mode)
                        .map(|(_, c)| c[2])
                        .unwrap_or(0.0);
                    rgb[0] = r_sample;
                    rgb[2] = b_sample;
                }

                // 8. Analog Colorizer + Z-axis beam modulation + CRT scanline grille
                let mut out_col = apply_colorizer(luma, rgb, time, &p);
                let scale = z_mod * grille;
                out_col[0] *= scale;
                out_col[1] *= scale;
                out_col[2] *= scale;

                self.frame_rgb[py * w + px] = out_col;
            }
        }
    }

    /// True Rutt/Etra scanline displacement ("Vasulka effect") forward-rasterizer:
    /// draws discrete horizontal CRT electron-beam scanlines lifted in Y/Z by image brightness.
    fn render_rutt_etra_scanlines(&mut self, intensity_scale: f32) {
        let w = self.width as usize;
        let h = self.height as usize;
        let out_aspect = self.width as f32 / self.height as f32;
        let src_aspect = self.source.width as f32 / self.source.height as f32;
        let scale_u = if src_aspect >= out_aspect {
            1.0
        } else {
            src_aspect / out_aspect
        };
        let scale_v = if src_aspect >= out_aspect {
            out_aspect / src_aspect
        } else {
            1.0
        };

        let p = self.params.clone();
        let time = self.time;
        let ramp = self.ramp_value();
        let rows = p.scanline_count.clamp(16, 220) as usize;
        let cols: usize = 200;

        let pitch = p.tilt_x * (PI / 180.0);
        let yaw = p.tilt_y * (PI / 180.0) + p.auto_spin_y * time * std::f32::consts::TAU;
        let roll = p.rot_z * (PI / 180.0);

        let (sp, cp) = pitch.sin_cos();
        let (sy, cy) = yaw.sin_cos();
        let (sr, cr) = roll.sin_cos();

        let r00 = cr * cy;
        let r01 = cr * sy * sp - sr * cp;
        let r02 = cr * sy * cp + sr * sp;
        let r10 = sr * cy;
        let r11 = sr * sy * sp + cr * cp;
        let r12 = sr * sy * cp - cr * sp;
        let r20 = -sy;
        let r21 = cy * sp;
        let r22 = cy * cp;

        let cam_dist = 2.6 - p.perspective.clamp(0.0, 1.5) * 1.05;
        let zoom_factor = (1.0 + p.auto_zoom * (ramp * 2.0 - 1.0)).max(0.2);
        let crawl_off_x = p.crawl_x * ramp * 2.0;
        let crawl_off_y = p.crawl_y * ramp * 2.0;
        let sections = p.sections.clamp(1, 5);
        let sec_f = sections as f32;
        let thickness = p.beam_thickness.clamp(0.6, 3.5);

        // Keep previous row projected points when wireframe grid mode is active
        let mut prev_row: Vec<Option<(f32, f32, [f32; 3])>> = if p.scanline_grid {
            vec![None; cols]
        } else {
            Vec::new()
        };
        let mut curr_row: Vec<Option<(f32, f32, [f32; 3])>> = if p.scanline_grid {
            vec![None; cols]
        } else {
            Vec::new()
        };

        for row in 0..rows {
            let tv = (row as f32 + 0.5) / rows as f32;
            let base_v = (tv * 2.0 - 1.0) * scale_v;

            let sec_idx = ((tv * sec_f).floor()).min(sec_f - 1.0);
            let centered_idx = sec_idx - (sec_f - 1.0) * 0.5;
            let sec_dir = if (sec_idx as i32) % 2 == 0 { 1.0 } else { -1.0 };
            let sec_phase = if sections > 1 {
                sec_idx * p.section_phase
            } else {
                0.0
            };

            let mut prev_pt: Option<(f32, f32, [f32; 3])> = None;

            for col in 0..cols {
                let tu = col as f32 / (cols - 1) as f32;
                let base_u = (tu * 2.0 - 1.0) * scale_u;

                let (luma, src_rgb) = self
                    .sample_source(tu, tv, EdgeMode::Blank)
                    .unwrap_or((0.0, [0.0; 3]));

                let mut x = base_u;
                let mut y = base_v;
                let mut z_mod = 1.0f32;

                // Forward oscillator deflection
                apply_oscillator_forward(&p.osc_a, time, sec_phase, &mut x, &mut y, &mut z_mod);
                apply_oscillator_forward(&p.osc_b, time, sec_phase, &mut x, &mut y, &mut z_mod);

                // Raster sectioning
                if sections > 1 {
                    let swing = (time * p.section_speed * std::f32::consts::TAU
                        + sec_idx * p.section_phase * std::f32::consts::TAU)
                        .sin()
                        * p.section_swing
                        * sec_dir;
                    x += swing;
                    y += centered_idx * p.section_spread;
                    if p.section_twist.abs() > 0.01 {
                        let slice_cy = ((sec_idx + 0.5) / sec_f) * 2.0 - 1.0;
                        let ang = centered_idx * p.section_twist * (PI / 180.0);
                        let (sa, ca) = ang.sin_cos();
                        let dx = x;
                        let dy = y - slice_cy;
                        x = dx * ca - dy * sa;
                        y = dx * sa + dy * ca + slice_cy;
                    }
                }

                // Size, shear, keystone, bias & crawl
                x *= p.size_x * zoom_factor;
                y *= p.size_y * zoom_factor;

                let sx_val = x + p.shear_x * y;
                let sy_val = y + p.shear_y * x;
                x = sx_val;
                y = sy_val;

                if p.keystone.abs() > 0.001 {
                    x *= (1.0 + p.keystone * y).max(0.25);
                }

                x += p.pos_x + crawl_off_x;
                y += p.pos_y + crawl_off_y;

                // Core Rutt/Etra "Vasulka Effect": brightness lifts the beam vertically & in 3D Z!
                // Subtracting from y lifts upward on screen; z extrudes toward the viewer for 3D tilt.
                let lift = luma * p.luma_disp_y;
                x += luma * p.luma_disp_x;
                y -= lift * 0.72;
                let z = -lift * 1.15;

                // 3D rotation
                let rx = x * r00 + y * r01 + z * r02;
                let ry = x * r10 + y * r11 + z * r12;
                let rz = x * r20 + y * r21 + z * r22;

                let denom = cam_dist + rz;
                if denom < 0.25 {
                    prev_pt = None;
                    if p.scanline_grid {
                        curr_row[col] = None;
                    }
                    continue;
                }

                let mut proj_x = (rx * cam_dist) / denom;
                let mut proj_y = (ry * cam_dist) / denom;

                if p.barrel.abs() > 0.001 {
                    let r2 = proj_x * proj_x + proj_y * proj_y;
                    let k = 1.0 - p.barrel * 0.5 * r2;
                    proj_x *= k;
                    proj_y *= k;
                }

                let screen_x = (proj_x * 0.5 + 0.5) * w as f32;
                let screen_y = (proj_y * 0.5 + 0.5) * h as f32;

                // Beam color & Z-axis intensity modulation
                let beam_luma = (luma * p.beam_z_mod + (1.0 - p.beam_z_mod) * (0.28 + 0.72 * luma))
                    .clamp(0.0, 1.0);
                let mut col_rgb = apply_colorizer(luma.max(0.08), src_rgb, time, &p);
                let gain = beam_luma * z_mod * intensity_scale * 1.15;
                col_rgb[0] *= gain;
                col_rgb[1] *= gain;
                col_rgb[2] *= gain;

                if let Some((px0, py0, c0)) = prev_pt {
                    let avg_col = [
                        (c0[0] + col_rgb[0]) * 0.5,
                        (c0[1] + col_rgb[1]) * 0.5,
                        (c0[2] + col_rgb[2]) * 0.5,
                    ];
                    if avg_col[0] + avg_col[1] + avg_col[2] > 0.015 {
                        draw_beam_segment(
                            &mut self.frame_rgb,
                            w,
                            h,
                            px0,
                            py0,
                            screen_x,
                            screen_y,
                            avg_col,
                            thickness,
                        );
                    }
                }

                if p.scanline_grid {
                    if let Some((vx0, vy0, vc0)) = prev_row[col] {
                        let grid_col = [
                            (vc0[0] + col_rgb[0]) * 0.18,
                            (vc0[1] + col_rgb[1]) * 0.18,
                            (vc0[2] + col_rgb[2]) * 0.18,
                        ];
                        if grid_col[0] + grid_col[1] + grid_col[2] > 0.015 {
                            draw_beam_segment(
                                &mut self.frame_rgb,
                                w,
                                h,
                                vx0,
                                vy0,
                                screen_x,
                                screen_y,
                                grid_col,
                                (thickness * 0.7).max(0.7),
                            );
                        }
                    }
                    curr_row[col] = Some((screen_x, screen_y, col_rgb));
                }

                prev_pt = Some((screen_x, screen_y, col_rgb));
            }

            if p.scanline_grid {
                std::mem::swap(&mut prev_row, &mut curr_row);
                curr_row.fill(None);
            }
        }
    }

    /// CRT Phosphor Persistence, Separable Bloom Halation, Vignette, and RGBA8 packing.
    fn apply_crt_postprocess(&mut self) {
        let w = self.width as usize;
        let h = self.height as usize;
        let persistence = self.params.persistence.clamp(0.0, 0.94);
        let bloom = self.params.bloom.clamp(0.0, 1.0);
        let vignette = self.params.vignette.clamp(0.0, 0.85);

        // 1. Phosphor persistence / feedback trails
        if persistence > 0.005 {
            for i in 0..self.frame_rgb.len() {
                let cur = self.frame_rgb[i];
                let prev = self.phosphor_rgb[i];
                let decayed = [
                    prev[0] * persistence,
                    prev[1] * persistence,
                    prev[2] * persistence,
                ];
                // Peak-hold + soft phosphor additive trail
                let blended = [
                    cur[0].max(decayed[0]) + cur[0].min(decayed[0]) * 0.25,
                    cur[1].max(decayed[1]) + cur[1].min(decayed[1]) * 0.25,
                    cur[2].max(decayed[2]) + cur[2].min(decayed[2]) * 0.25,
                ];
                self.phosphor_rgb[i] = [
                    blended[0].min(1.6),
                    blended[1].min(1.6),
                    blended[2].min(1.6),
                ];
            }
        } else {
            self.phosphor_rgb.copy_from_slice(&self.frame_rgb);
        }

        // 2. Fast half-resolution separable CRT phosphor bloom
        let bw = (w / 2).max(1);
        let bh = (h / 2).max(1);
        if bloom > 0.01 {
            // Downsample bright highlights
            for by in 0..bh {
                let sy = (by * 2).min(h - 1);
                let sy1 = (sy + 1).min(h - 1);
                for bx in 0..bw {
                    let sx = (bx * 2).min(w - 1);
                    let sx1 = (sx + 1).min(w - 1);
                    let c00 = self.phosphor_rgb[sy * w + sx];
                    let c10 = self.phosphor_rgb[sy * w + sx1];
                    let c01 = self.phosphor_rgb[sy1 * w + sx];
                    let c11 = self.phosphor_rgb[sy1 * w + sx1];
                    let mut avg = [
                        (c00[0] + c10[0] + c01[0] + c11[0]) * 0.25,
                        (c00[1] + c10[1] + c01[1] + c11[1]) * 0.25,
                        (c00[2] + c10[2] + c01[2] + c11[2]) * 0.25,
                    ];
                    // Soft threshold so dark backdrop stays clean
                    let l = 0.299 * avg[0] + 0.587 * avg[1] + 0.114 * avg[2];
                    let knee = ((l - 0.18) / 0.35).clamp(0.0, 1.0);
                    avg[0] *= knee;
                    avg[1] *= knee;
                    avg[2] *= knee;
                    self.bloom_a[by * bw + bx] = avg;
                }
            }

            // Horizontal separable blur (radius 4)
            let radius: isize = 4;
            let inv_k = 1.0 / (radius * 2 + 1) as f32;
            for by in 0..bh {
                let row_off = by * bw;
                for bx in 0..bw {
                    let mut acc = [0.0f32; 3];
                    for dx in -radius..=radius {
                        let ix = (bx as isize + dx).clamp(0, (bw - 1) as isize) as usize;
                        let c = self.bloom_a[row_off + ix];
                        acc[0] += c[0];
                        acc[1] += c[1];
                        acc[2] += c[2];
                    }
                    self.bloom_b[row_off + bx] = [acc[0] * inv_k, acc[1] * inv_k, acc[2] * inv_k];
                }
            }

            // Vertical separable blur (radius 4)
            for by in 0..bh {
                for bx in 0..bw {
                    let mut acc = [0.0f32; 3];
                    for dy in -radius..=radius {
                        let iy = (by as isize + dy).clamp(0, (bh - 1) as isize) as usize;
                        let c = self.bloom_b[iy * bw + bx];
                        acc[0] += c[0];
                        acc[1] += c[1];
                        acc[2] += c[2];
                    }
                    self.bloom_a[by * bw + bx] = [acc[0] * inv_k, acc[1] * inv_k, acc[2] * inv_k];
                }
            }
        }

        // 3. Final composite, vignette, soft CRT highlight roll-off, and RGBA8 output
        let inv_w = 2.0 / self.width as f32;
        let inv_h = 2.0 / self.height as f32;
        let bloom_gain = bloom * 0.95;

        for py in 0..h {
            let ny = (py as f32 + 0.5) * inv_h - 1.0;
            let ny2 = ny * ny;
            let by = (py / 2).min(bh - 1);
            for px in 0..w {
                let idx = py * w + px;
                let mut col = self.phosphor_rgb[idx];

                if bloom > 0.01 {
                    let bx = (px / 2).min(bw - 1);
                    let glow = self.bloom_a[by * bw + bx];
                    col[0] += glow[0] * bloom_gain;
                    col[1] += glow[1] * bloom_gain;
                    col[2] += glow[2] * bloom_gain;
                }

                if vignette > 0.001 {
                    let nx = (px as f32 + 0.5) * inv_w - 1.0;
                    let r2 = (nx * nx + ny2) * 0.5;
                    let vig = (1.0 - vignette * r2).clamp(0.15, 1.0);
                    col[0] *= vig;
                    col[1] *= vig;
                    col[2] *= vig;
                }

                // Soft phosphor tone mapping (preserves vivid saturation while glowing smoothly)
                let out_idx = idx * 4;
                self.output_rgba[out_idx] = tone_u8(col[0]);
                self.output_rgba[out_idx + 1] = tone_u8(col[1]);
                self.output_rgba[out_idx + 2] = tone_u8(col[2]);
                self.output_rgba[out_idx + 3] = 255;
            }
        }
    }

    /// Bilinearly sample `(luma, rgb)` from the Vidicon preprocessed buffer.
    #[inline]
    fn sample_source(&self, mut tu: f32, mut tv: f32, edge: EdgeMode) -> Option<(f32, [f32; 3])> {
        match edge {
            EdgeMode::Blank => {
                if !(0.0..=1.0).contains(&tu) || !(0.0..=1.0).contains(&tv) {
                    return None;
                }
            }
            EdgeMode::Wrap => {
                tu = tu.rem_euclid(1.0);
                tv = tv.rem_euclid(1.0);
            }
            EdgeMode::Mirror => {
                tu = mirror_01(tu);
                tv = mirror_01(tv);
            }
        }

        let sw = self.source.width as usize;
        let sh = self.source.height as usize;
        let x = tu * (sw - 1) as f32;
        let y = tv * (sh - 1) as f32;

        let x0 = x.floor() as usize;
        let y0 = y.floor() as usize;
        let x1 = (x0 + 1).min(sw - 1);
        let y1 = (y0 + 1).min(sh - 1);
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;

        let i00 = y0 * sw + x0;
        let i10 = y0 * sw + x1;
        let i01 = y1 * sw + x0;
        let i11 = y1 * sw + x1;

        let w00 = (1.0 - fx) * (1.0 - fy);
        let w10 = fx * (1.0 - fy);
        let w01 = (1.0 - fx) * fy;
        let w11 = fx * fy;

        let luma = self.preproc_luma[i00] * w00
            + self.preproc_luma[i10] * w10
            + self.preproc_luma[i01] * w01
            + self.preproc_luma[i11] * w11;

        let c00 = self.preproc_rgb[i00];
        let c10 = self.preproc_rgb[i10];
        let c01 = self.preproc_rgb[i01];
        let c11 = self.preproc_rgb[i11];

        let rgb = [
            c00[0] * w00 + c10[0] * w10 + c01[0] * w01 + c11[0] * w11,
            c00[1] * w00 + c10[1] * w10 + c01[1] * w01 + c11[1] * w11,
            c00[2] * w00 + c10[2] * w10 + c01[2] * w01 + c11[2] * w11,
        ];

        Some((luma, rgb))
    }
}

#[inline]
fn mirror_01(v: f32) -> f32 {
    let m = v.rem_euclid(2.0);
    if m <= 1.0 { m } else { 2.0 - m }
}

#[inline]
fn tone_u8(x: f32) -> u8 {
    if x <= 0.0 {
        return 0;
    }
    // Gentle shoulder above 0.85 to mimic CRT phosphor saturation
    let mapped = if x <= 0.85 {
        x
    } else {
        0.85 + 0.15 * ((x - 0.85) / 0.45).tanh()
    };
    (mapped.clamp(0.0, 1.0) * 255.0) as u8
}

#[inline]
fn apply_oscillator_inverse(
    osc: &Oscillator,
    time: f32,
    sec_phase: f32,
    u: &mut f32,
    v: &mut f32,
    z_mod: &mut f32,
) {
    if osc.target == OscTarget::Off || osc.amplitude.abs() < 0.0005 {
        return;
    }
    let phase_t = time * osc.speed + sec_phase;
    match osc.target {
        OscTarget::Off => {}
        OscTarget::VertToX => {
            *u -= osc.amplitude * osc.waveform.sample(*v * 0.5 * osc.frequency + phase_t);
        }
        OscTarget::HorizToY => {
            *v -= osc.amplitude * osc.waveform.sample(*u * 0.5 * osc.frequency + phase_t);
        }
        OscTarget::HorizToX => {
            *u -= osc.amplitude * osc.waveform.sample(*u * 0.5 * osc.frequency + phase_t);
        }
        OscTarget::VertToY => {
            *v -= osc.amplitude * osc.waveform.sample(*v * 0.5 * osc.frequency + phase_t);
        }
        OscTarget::RadialSpiral => {
            let r = (*u * *u + *v * *v).sqrt();
            let ang = osc.amplitude * 2.8 * osc.waveform.sample(r * osc.frequency * 0.5 + phase_t);
            let (sa, ca) = ang.sin_cos();
            let nu = *u * ca - *v * sa;
            let nv = *u * sa + *v * ca;
            *u = nu;
            *v = nv;
        }
        OscTarget::SizePulse => {
            let r = (*u * *u + *v * *v).sqrt();
            let s = (1.0 + osc.amplitude * osc.waveform.sample(r * osc.frequency * 0.5 + phase_t))
                .max(0.25);
            *u /= s;
            *v /= s;
        }
        OscTarget::LumaZ => {
            let w = osc.waveform.sample(*v * 0.5 * osc.frequency + phase_t);
            *z_mod *= (1.0 + osc.amplitude * w).clamp(0.15, 1.85);
        }
    }
}

#[inline]
fn apply_oscillator_forward(
    osc: &Oscillator,
    time: f32,
    sec_phase: f32,
    x: &mut f32,
    y: &mut f32,
    z_mod: &mut f32,
) {
    if osc.target == OscTarget::Off || osc.amplitude.abs() < 0.0005 {
        return;
    }
    let phase_t = time * osc.speed + sec_phase;
    match osc.target {
        OscTarget::Off => {}
        OscTarget::VertToX => {
            *x += osc.amplitude * osc.waveform.sample(*y * 0.5 * osc.frequency + phase_t);
        }
        OscTarget::HorizToY => {
            *y += osc.amplitude * osc.waveform.sample(*x * 0.5 * osc.frequency + phase_t);
        }
        OscTarget::HorizToX => {
            *x += osc.amplitude * osc.waveform.sample(*x * 0.5 * osc.frequency + phase_t);
        }
        OscTarget::VertToY => {
            *y += osc.amplitude * osc.waveform.sample(*y * 0.5 * osc.frequency + phase_t);
        }
        OscTarget::RadialSpiral => {
            let r = (*x * *x + *y * *y).sqrt();
            let ang = osc.amplitude * 2.8 * osc.waveform.sample(r * osc.frequency * 0.5 + phase_t);
            let (sa, ca) = ang.sin_cos();
            let nx = *x * ca - *y * sa;
            let ny = *x * sa + *y * ca;
            *x = nx;
            *y = ny;
        }
        OscTarget::SizePulse => {
            let r = (*x * *x + *y * *y).sqrt();
            let s = (1.0 + osc.amplitude * osc.waveform.sample(r * osc.frequency * 0.5 + phase_t))
                .max(0.25);
            *x *= s;
            *y *= s;
        }
        OscTarget::LumaZ => {
            let w = osc.waveform.sample(*y * 0.5 * osc.frequency + phase_t);
            *z_mod *= (1.0 + osc.amplitude * w).clamp(0.15, 1.85);
        }
    }
}

/// Anti-aliased additive CRT electron-beam line segment rasterizer.
#[allow(clippy::too_many_arguments)]
fn draw_beam_segment(
    buf: &mut [[f32; 3]],
    w: usize,
    h: usize,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    col: [f32; 3],
    thickness: f32,
) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist > (w.max(h) as f32) * 0.45 {
        return;
    }

    let steps = (dist * 1.15).ceil().max(1.0) as usize;
    let inv_steps = 1.0 / steps as f32;
    let radius = (thickness * 0.5).max(0.45);
    let r_ceil = radius.ceil() as isize;

    for s in 0..=steps {
        let t = s as f32 * inv_steps;
        let cx = x0 + dx * t;
        let cy = y0 + dy * t;

        let ix_c = cx.floor() as isize;
        let iy_c = cy.floor() as isize;

        for oy in -r_ceil..=r_ceil {
            let py = iy_c + oy;
            if py < 0 || py >= h as isize {
                continue;
            }
            let py_f = py as f32 + 0.5 - cy;
            let row_off = (py as usize) * w;
            for ox in -r_ceil..=r_ceil {
                let px = ix_c + ox;
                if px < 0 || px >= w as isize {
                    continue;
                }
                let px_f = px as f32 + 0.5 - cx;
                let d = (px_f * px_f + py_f * py_f).sqrt();
                if d < radius + 0.65 {
                    let cov = (1.0 - (d / (radius + 0.65))).clamp(0.0, 1.0);
                    let wgt = cov * cov * 0.78;
                    let dst = &mut buf[row_off + px as usize];
                    dst[0] = (dst[0] + col[0] * wgt).min(1.8);
                    dst[1] = (dst[1] + col[1] * wgt).min(1.8);
                    dst[2] = (dst[2] + col[2] * wgt).min(1.8);
                }
            }
        }
    }
}
