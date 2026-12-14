use scanimate_wasm::{
    engine_apply_preset, engine_create, engine_destroy, engine_export_gif, engine_export_gif_ptr,
    engine_get_band_rgb, engine_get_param, engine_gif_capture_begin, engine_gif_capture_finish,
    engine_gif_capture_frame, engine_height, engine_load_pattern, engine_render_current,
    engine_set_band_rgb, engine_set_param, engine_step_render, engine_width,
};

#[test]
fn wasm_abi_roundtrip_and_gif_export() {
    let handle = engine_create(160, 120);
    assert!(!handle.is_null());

    unsafe {
        assert_eq!(engine_width(handle), 160);
        assert_eq!(engine_height(handle), 120);

        engine_load_pattern(handle, 1);
        engine_apply_preset(handle, 2);

        // Verify every parameter slot is readable and writable
        for id in 0..57u32 {
            let v = engine_get_param(handle, id);
            engine_set_param(handle, id, v);
            let v2 = engine_get_param(handle, id);
            assert!(
                (v - v2).abs() < 1e-4,
                "param {id} mismatch after roundtrip: {v} vs {v2}"
            );
        }

        // Verify custom colorizer band RGB read/write
        engine_set_band_rgb(handle, 1, 0x12, 0xAB, 0xEF);
        assert_eq!(engine_get_band_rgb(handle, 1), 0x12ABEF);

        let ptr1 = engine_render_current(handle);
        assert!(!ptr1.is_null());
        let ptr2 = engine_step_render(handle, 0.033);
        assert!(!ptr2.is_null());

        let gif_len = engine_export_gif(handle, 120, 90, 5, 10);
        assert!(gif_len > 100);
        let gif_ptr = engine_export_gif_ptr(handle);
        assert!(!gif_ptr.is_null());
        let header = std::slice::from_raw_parts(gif_ptr, 6);
        assert_eq!(header, b"GIF89a");

        // Verify incremental keyframe GIF capture API
        engine_gif_capture_begin(handle, 120, 90, 10);
        for i in 0..4u32 {
            engine_set_param(handle, 12, (i as f32) * 15.0);
            engine_gif_capture_frame(handle, 0.1);
        }
        let kf_gif_len = engine_gif_capture_finish(handle);
        assert!(kf_gif_len > 100);
        let kf_header = std::slice::from_raw_parts(engine_export_gif_ptr(handle), 6);
        assert_eq!(kf_header, b"GIF89a");

        engine_destroy(handle);
    }
}
