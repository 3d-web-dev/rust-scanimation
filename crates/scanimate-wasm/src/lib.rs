//! WebAssembly C-ABI bindings for `rust-scanimation`.
//!
//! Zero external JS/WASM bundler tools required: compiles cleanly via
//! `cargo build --release --target wasm32-unknown-unknown -p scanimate-wasm`.

use std::slice;

use rust_scanimation::{
    ColorizerMode, EdgeMode, OscTarget, PresetId, RampMode, RenderMode, ScanimateEngine,
    SourceMedia, TestPattern, Waveform, decode_bytes, encode_gif, resize_rgba_bilinear,
};

pub struct WasmState {
    engine: ScanimateEngine,
    export_buf: Vec<u8>,
    gif_frames: Vec<Vec<u8>>,
    gif_export_w: u16,
    gif_export_h: u16,
    gif_delay_cs: u16,
    last_error: String,
}

/// Allocate `len` bytes in WASM linear memory for JS -> Rust transfers.
#[unsafe(no_mangle)]
pub extern "C" fn wasm_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Free a buffer previously allocated via `wasm_alloc`.
///
/// # Safety
/// `ptr` must have been returned by `wasm_alloc(len)` and not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wasm_dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        let cap = len.max(1);
        // SAFETY: Matches `wasm_alloc(len)` allocation layout.
        unsafe {
            drop(Vec::from_raw_parts(ptr, 0, cap));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_create(width: u32, height: u32) -> *mut WasmState {
    let state = Box::new(WasmState {
        engine: ScanimateEngine::new(width, height),
        export_buf: Vec::new(),
        gif_frames: Vec::new(),
        gif_export_w: 480,
        gif_export_h: 360,
        gif_delay_cs: 7,
        last_error: String::new(),
    });
    Box::into_raw(state)
}

/// Destroy an engine handle created by `engine_create`.
///
/// # Safety
/// `handle` must be a valid non-null pointer returned by `engine_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_destroy(handle: *mut WasmState) {
    if !handle.is_null() {
        // SAFETY: Ownership transfers back to Box and drops cleanly.
        unsafe {
            drop(Box::from_raw(handle));
        }
    }
}

/// # Safety
/// `handle` must be a valid pointer from `engine_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_resize(handle: *mut WasmState, width: u32, height: u32) {
    let Some(state) = (unsafe { handle.as_mut() }) else {
        return;
    };
    state.engine.resize_output(width, height);
}

/// Decode an uploaded GIF, JPEG, or PNG buffer inside Rust/WASM.
/// Returns `0` on success, `-1` on error (inspect `engine_last_error_*`).
///
/// # Safety
/// `handle` must be valid and `ptr..ptr+len` must be readable WASM memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_load_encoded(
    handle: *mut WasmState,
    ptr: *const u8,
    len: usize,
) -> i32 {
    let Some(state) = (unsafe { handle.as_mut() }) else {
        return -1;
    };
    if ptr.is_null() || len == 0 {
        state.last_error = "Empty file buffer".into();
        return -1;
    }
    let bytes = unsafe { slice::from_raw_parts(ptr, len) };
    match decode_bytes(bytes) {
        Ok(media) => {
            state.engine.load_media(media);
            state.last_error.clear();
            0
        }
        Err(err) => {
            state.last_error = err.to_string();
            -1
        }
    }
}

/// Load a raw RGBA8 frame (used for WebP fallback or live text-card generator).
///
/// # Safety
/// `handle` must be valid and `ptr..ptr+len` must be readable WASM memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_load_rgba(
    handle: *mut WasmState,
    width: u32,
    height: u32,
    ptr: *const u8,
    len: usize,
) -> i32 {
    let Some(state) = (unsafe { handle.as_mut() }) else {
        return -1;
    };
    if ptr.is_null() || len == 0 {
        state.last_error = "Empty RGBA buffer".into();
        return -1;
    }
    let bytes = unsafe { slice::from_raw_parts(ptr, len) };
    match SourceMedia::from_rgba(width, height, bytes.to_vec()) {
        Ok(media) => {
            state.engine.load_media(media);
            state.last_error.clear();
            0
        }
        Err(err) => {
            state.last_error = err.to_string();
            -1
        }
    }
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_load_pattern(handle: *mut WasmState, pattern_id: u32) {
    let Some(state) = (unsafe { handle.as_mut() }) else {
        return;
    };
    state
        .engine
        .load_test_pattern(TestPattern::from_u32(pattern_id));
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_apply_preset(handle: *mut WasmState, preset_id: u32) {
    let Some(state) = (unsafe { handle.as_mut() }) else {
        return;
    };
    state.engine.apply_preset(PresetId::from_u32(preset_id));
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_trigger_ramp(handle: *mut WasmState) {
    if let Some(state) = unsafe { handle.as_mut() } {
        state.engine.trigger_ramp();
    }
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_clear_phosphor(handle: *mut WasmState) {
    if let Some(state) = unsafe { handle.as_mut() } {
        state.engine.clear_phosphor();
    }
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_set_manual_frame(handle: *mut WasmState, frame_idx: i32) {
    if let Some(state) = unsafe { handle.as_mut() } {
        if frame_idx < 0 {
            state.engine.set_manual_frame(None);
        } else {
            state.engine.set_manual_frame(Some(frame_idx as usize));
        }
    }
}

/// Advance analog clocks by `dt_sec` and render a CRT frame. Returns pointer to RGBA8 output.
///
/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_step_render(handle: *mut WasmState, dt_sec: f32) -> *const u8 {
    let Some(state) = (unsafe { handle.as_mut() }) else {
        return std::ptr::null();
    };
    state.engine.step_and_render(dt_sec).as_ptr()
}

/// Render current frame without advancing clocks. Returns pointer to RGBA8 output.
///
/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_render_current(handle: *mut WasmState) -> *const u8 {
    let Some(state) = (unsafe { handle.as_mut() }) else {
        return std::ptr::null();
    };
    state.engine.render_current().as_ptr()
}

/// Encode a looping animated GIF into internal export buffer; returns byte length (0 on error).
///
/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_export_gif(
    handle: *mut WasmState,
    export_w: u32,
    export_h: u32,
    frame_count: u32,
    fps: u32,
) -> usize {
    let Some(state) = (unsafe { handle.as_mut() }) else {
        return 0;
    };
    let w = export_w.clamp(120, 640) as u16;
    let h = export_h.clamp(90, 480) as u16;
    match state.engine.export_animated_gif(w, h, frame_count, fps) {
        Ok(bytes) => {
            state.export_buf = bytes;
            state.last_error.clear();
            state.export_buf.len()
        }
        Err(err) => {
            state.export_buf.clear();
            state.last_error = err.to_string();
            0
        }
    }
}

/// # Safety
/// `handle` must be a valid pointer from `engine_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_export_gif_ptr(handle: *const WasmState) -> *const u8 {
    let Some(state) = (unsafe { handle.as_ref() }) else {
        return std::ptr::null();
    };
    state.export_buf.as_ptr()
}

/// Begin incremental frame-by-frame GIF capture (used for keyframe-animated GIF exports).
///
/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_gif_capture_begin(
    handle: *mut WasmState,
    export_w: u32,
    export_h: u32,
    fps: u32,
) {
    let Some(state) = (unsafe { handle.as_mut() }) else {
        return;
    };
    let fps = fps.clamp(5, 30);
    state.gif_frames.clear();
    state.gif_export_w = export_w.clamp(120, 640) as u16;
    state.gif_export_h = export_h.clamp(90, 480) as u16;
    state.gif_delay_cs = ((100.0 / fps as f32).round() as u16).max(3);
    state.engine.clear_phosphor();
}

/// Step the engine with its current parameters and append one frame to the incremental GIF buffer.
///
/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_gif_capture_frame(handle: *mut WasmState, dt_sec: f32) {
    let Some(state) = (unsafe { handle.as_mut() }) else {
        return;
    };
    if state.gif_frames.len() >= 180 {
        return;
    }
    let cur_w = state.engine.width();
    let cur_h = state.engine.height();
    let ew = u32::from(state.gif_export_w);
    let eh = u32::from(state.gif_export_h);
    let rgba = state.engine.step_and_render(dt_sec);
    let frame = if ew == cur_w && eh == cur_h {
        rgba.to_vec()
    } else {
        resize_rgba_bilinear(rgba, cur_w, cur_h, ew, eh)
    };
    state.gif_frames.push(frame);
}

/// Finish incremental GIF capture, encode into `export_buf`, and return byte length (0 on error).
///
/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_gif_capture_finish(handle: *mut WasmState) -> usize {
    let Some(state) = (unsafe { handle.as_mut() }) else {
        return 0;
    };
    let delay_cs = state.gif_delay_cs;
    let refs: Vec<(&[u8], u16)> = state
        .gif_frames
        .iter()
        .map(|buf| (buf.as_slice(), delay_cs))
        .collect();
    let res = encode_gif(state.gif_export_w, state.gif_export_h, &refs);
    state.gif_frames.clear();
    match res {
        Ok(bytes) => {
            state.export_buf = bytes;
            state.last_error.clear();
            state.export_buf.len()
        }
        Err(err) => {
            state.export_buf.clear();
            state.last_error = err.to_string();
            0
        }
    }
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_last_error_ptr(handle: *const WasmState) -> *const u8 {
    let Some(state) = (unsafe { handle.as_ref() }) else {
        return std::ptr::null();
    };
    state.last_error.as_ptr()
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_last_error_len(handle: *const WasmState) -> usize {
    let Some(state) = (unsafe { handle.as_ref() }) else {
        return 0;
    };
    state.last_error.len()
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_width(handle: *const WasmState) -> u32 {
    unsafe { handle.as_ref() }
        .map(|s| s.engine.width())
        .unwrap_or(0)
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_height(handle: *const WasmState) -> u32 {
    unsafe { handle.as_ref() }
        .map(|s| s.engine.height())
        .unwrap_or(0)
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_source_width(handle: *const WasmState) -> u32 {
    unsafe { handle.as_ref() }
        .map(|s| s.engine.source_width())
        .unwrap_or(0)
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_source_height(handle: *const WasmState) -> u32 {
    unsafe { handle.as_ref() }
        .map(|s| s.engine.source_height())
        .unwrap_or(0)
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_source_frame_count(handle: *const WasmState) -> u32 {
    unsafe { handle.as_ref() }
        .map(|s| s.engine.source_frame_count() as u32)
        .unwrap_or(0)
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_active_source_frame(handle: *const WasmState) -> u32 {
    unsafe { handle.as_ref() }
        .map(|s| s.engine.active_source_frame() as u32)
        .unwrap_or(0)
}

/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_source_duration_ms(handle: *const WasmState) -> u32 {
    unsafe { handle.as_ref() }
        .map(|s| s.engine.source_duration_ms())
        .unwrap_or(0)
}

/// Set one of the 4 custom colorizer RGB bands.
///
/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_set_band_rgb(
    handle: *mut WasmState,
    band_idx: u32,
    r: u8,
    g: u8,
    b: u8,
) {
    let Some(state) = (unsafe { handle.as_mut() }) else {
        return;
    };
    if let Some(slot) = state
        .engine
        .params_mut()
        .colorizer_bands
        .get_mut(band_idx as usize)
    {
        *slot = [r, g, b];
    }
}

/// Read a custom colorizer RGB band as packed `0xRRGGBB`.
///
/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_get_band_rgb(handle: *const WasmState, band_idx: u32) -> u32 {
    let Some(state) = (unsafe { handle.as_ref() }) else {
        return 0;
    };
    let [r, g, b] = state
        .engine
        .params()
        .colorizer_bands
        .get(band_idx as usize)
        .copied()
        .unwrap_or([0, 0, 0]);
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

// Parameter ID table (kept in sync with `web/app.js`):
//  0: render_mode          1: edge_mode
//  2: input_gain           3: input_contrast       4: input_threshold
//  5: input_edge_mix       6: input_invert         7: gif_speed
//  8: pos_x                9: pos_y               10: size_x              11: size_y
// 12: rot_z               13: tilt_x              14: tilt_y              15: perspective
// 16: shear_x             17: shear_y             18: keystone            19: barrel
// 20: osc_a.waveform      21: osc_a.target        22: osc_a.frequency     23: osc_a.amplitude    24: osc_a.speed
// 25: osc_b.waveform      26: osc_b.target        27: osc_b.frequency     28: osc_b.amplitude    29: osc_b.speed
// 30: sections            31: section_spread      32: section_swing       33: section_twist
// 34: section_phase       35: section_speed
// 36: ramp_mode           37: ramp_speed          38: crawl_x             39: crawl_y
// 40: auto_spin_y         41: auto_zoom
// 42: scanline_count      43: luma_disp_y         44: luma_disp_x         45: beam_thickness
// 46: beam_z_mod          47: scanline_grid
// 48: colorizer_mode      49: colorizer_mix       50: colorizer_phase     51: colorizer_cycle_speed
// 52: persistence         53: bloom               54: scanline_grille     55: chroma_aberration  56: vignette

/// Update a single numeric parameter by ID.
///
/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_set_param(handle: *mut WasmState, param_id: u32, value: f32) {
    let Some(state) = (unsafe { handle.as_mut() }) else {
        return;
    };
    let p = state.engine.params_mut();
    match param_id {
        0 => p.render_mode = RenderMode::from_u32(value.round().max(0.0) as u32),
        1 => p.edge_mode = EdgeMode::from_u32(value.round().max(0.0) as u32),
        2 => p.input_gain = value.clamp(0.2, 3.0),
        3 => p.input_contrast = value.clamp(0.2, 3.0),
        4 => p.input_threshold = value.clamp(0.0, 0.95),
        5 => p.input_edge_mix = value.clamp(0.0, 1.0),
        6 => p.input_invert = value >= 0.5,
        7 => p.gif_speed = value.clamp(0.0, 3.0),
        8 => p.pos_x = value.clamp(-1.0, 1.0),
        9 => p.pos_y = value.clamp(-1.0, 1.0),
        10 => p.size_x = value.clamp(0.2, 2.5),
        11 => p.size_y = value.clamp(0.2, 2.5),
        12 => p.rot_z = value.clamp(-180.0, 180.0),
        13 => p.tilt_x = value.clamp(-75.0, 75.0),
        14 => p.tilt_y = value.clamp(-75.0, 75.0),
        15 => p.perspective = value.clamp(0.0, 1.5),
        16 => p.shear_x = value.clamp(-1.0, 1.0),
        17 => p.shear_y = value.clamp(-1.0, 1.0),
        18 => p.keystone = value.clamp(-0.8, 0.8),
        19 => p.barrel = value.clamp(-0.8, 0.8),
        20 => p.osc_a.waveform = Waveform::from_u32(value.round().max(0.0) as u32),
        21 => p.osc_a.target = OscTarget::from_u32(value.round().max(0.0) as u32),
        22 => p.osc_a.frequency = value.clamp(0.1, 12.0),
        23 => p.osc_a.amplitude = value.clamp(0.0, 1.0),
        24 => p.osc_a.speed = value.clamp(-4.0, 4.0),
        25 => p.osc_b.waveform = Waveform::from_u32(value.round().max(0.0) as u32),
        26 => p.osc_b.target = OscTarget::from_u32(value.round().max(0.0) as u32),
        27 => p.osc_b.frequency = value.clamp(0.1, 12.0),
        28 => p.osc_b.amplitude = value.clamp(0.0, 1.0),
        29 => p.osc_b.speed = value.clamp(-4.0, 4.0),
        30 => p.sections = (value.round() as u32).clamp(1, 5),
        31 => p.section_spread = value.clamp(-0.6, 0.6),
        32 => p.section_swing = value.clamp(0.0, 0.8),
        33 => p.section_twist = value.clamp(-45.0, 45.0),
        34 => p.section_phase = value.clamp(0.0, 1.0),
        35 => p.section_speed = value.clamp(0.0, 3.0),
        36 => p.ramp_mode = RampMode::from_u32(value.round().max(0.0) as u32),
        37 => p.ramp_speed = value.clamp(0.05, 2.0),
        38 => p.crawl_x = value.clamp(-1.5, 1.5),
        39 => p.crawl_y = value.clamp(-1.5, 1.5),
        40 => p.auto_spin_y = value.clamp(-2.0, 2.0),
        41 => p.auto_zoom = value.clamp(-0.8, 0.8),
        42 => p.scanline_count = (value.round() as u32).clamp(24, 200),
        43 => p.luma_disp_y = value.clamp(-0.6, 0.6),
        44 => p.luma_disp_x = value.clamp(-0.4, 0.4),
        45 => p.beam_thickness = value.clamp(0.6, 3.5),
        46 => p.beam_z_mod = value.clamp(0.0, 1.0),
        47 => p.scanline_grid = value >= 0.5,
        48 => p.colorizer_mode = ColorizerMode::from_u32(value.round().max(0.0) as u32),
        49 => p.colorizer_mix = value.clamp(0.0, 1.0),
        50 => p.colorizer_phase = value.clamp(0.0, 1.0),
        51 => p.colorizer_cycle_speed = value.clamp(-2.0, 2.0),
        52 => p.persistence = value.clamp(0.0, 0.94),
        53 => p.bloom = value.clamp(0.0, 1.0),
        54 => p.scanline_grille = value.clamp(0.0, 0.8),
        55 => p.chroma_aberration = value.clamp(0.0, 1.0),
        56 => p.vignette = value.clamp(0.0, 0.8),
        _ => {}
    }
}

/// Read back a single numeric parameter by ID (for syncing UI with Rust presets).
///
/// # Safety
/// `handle` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_get_param(handle: *const WasmState, param_id: u32) -> f32 {
    let Some(state) = (unsafe { handle.as_ref() }) else {
        return 0.0;
    };
    let p = state.engine.params();
    match param_id {
        0 => (p.render_mode as u32) as f32,
        1 => (p.edge_mode as u32) as f32,
        2 => p.input_gain,
        3 => p.input_contrast,
        4 => p.input_threshold,
        5 => p.input_edge_mix,
        6 => {
            if p.input_invert {
                1.0
            } else {
                0.0
            }
        }
        7 => p.gif_speed,
        8 => p.pos_x,
        9 => p.pos_y,
        10 => p.size_x,
        11 => p.size_y,
        12 => p.rot_z,
        13 => p.tilt_x,
        14 => p.tilt_y,
        15 => p.perspective,
        16 => p.shear_x,
        17 => p.shear_y,
        18 => p.keystone,
        19 => p.barrel,
        20 => (p.osc_a.waveform as u32) as f32,
        21 => (p.osc_a.target as u32) as f32,
        22 => p.osc_a.frequency,
        23 => p.osc_a.amplitude,
        24 => p.osc_a.speed,
        25 => (p.osc_b.waveform as u32) as f32,
        26 => (p.osc_b.target as u32) as f32,
        27 => p.osc_b.frequency,
        28 => p.osc_b.amplitude,
        29 => p.osc_b.speed,
        30 => p.sections as f32,
        31 => p.section_spread,
        32 => p.section_swing,
        33 => p.section_twist,
        34 => p.section_phase,
        35 => p.section_speed,
        36 => (p.ramp_mode as u32) as f32,
        37 => p.ramp_speed,
        38 => p.crawl_x,
        39 => p.crawl_y,
        40 => p.auto_spin_y,
        41 => p.auto_zoom,
        42 => p.scanline_count as f32,
        43 => p.luma_disp_y,
        44 => p.luma_disp_x,
        45 => p.beam_thickness,
        46 => p.beam_z_mod,
        47 => {
            if p.scanline_grid {
                1.0
            } else {
                0.0
            }
        }
        48 => (p.colorizer_mode as u32) as f32,
        49 => p.colorizer_mix,
        50 => p.colorizer_phase,
        51 => p.colorizer_cycle_speed,
        52 => p.persistence,
        53 => p.bloom,
        54 => p.scanline_grille,
        55 => p.chroma_aberration,
        56 => p.vignette,
        _ => 0.0,
    }
}
