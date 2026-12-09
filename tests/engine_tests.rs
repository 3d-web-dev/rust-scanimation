use rust_scanimation::{
    ColorizerMode, PresetId, RenderMode, ScanimateEngine, ScanimateParams, TestPattern, Waveform,
    decode_bytes, encode_gif,
};

/// Minimal valid 1x1 baseline RGB JPEG (SOI..EOI) to verify `zune-jpeg` decoding end-to-end.
const TINY_1X1_JPEG: &[u8] = &[
    0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x01, 0x00, 0x48,
    0x00, 0x48, 0x00, 0x00, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0x03, 0x02, 0x02, 0x03, 0x02, 0x02, 0x03,
    0x03, 0x03, 0x03, 0x04, 0x03, 0x03, 0x04, 0x05, 0x08, 0x05, 0x05, 0x04, 0x04, 0x05, 0x0A, 0x07,
    0x07, 0x06, 0x08, 0x0C, 0x0A, 0x0C, 0x0C, 0x0B, 0x0A, 0x0B, 0x0B, 0x0D, 0x0E, 0x12, 0x10, 0x0D,
    0x0E, 0x11, 0x0E, 0x0B, 0x0B, 0x10, 0x16, 0x10, 0x11, 0x13, 0x14, 0x15, 0x15, 0x15, 0x0C, 0x0F,
    0x17, 0x18, 0x16, 0x14, 0x18, 0x12, 0x14, 0x15, 0x14, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x01,
    0x00, 0x01, 0x01, 0x01, 0x11, 0x00, 0xFF, 0xC4, 0x00, 0x14, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x09, 0xFF, 0xC4, 0x00, 0x14,
    0x10, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0x37, 0xFF, 0xD9,
];

#[test]
fn renders_all_presets_without_blank_output() {
    let mut engine = ScanimateEngine::new(240, 180);
    let presets = [
        PresetId::DolphinBroadcast,
        PresetId::RuttEtraRelief,
        PresetId::SectionedExplosion,
        PresetId::LiquidVortex,
        PresetId::Tumbling3DCard,
        PresetId::OscilloscopeP31,
        PresetId::ElectricRibbonCrawl,
        PresetId::CleanBypass,
    ];

    for preset in presets {
        engine.apply_preset(preset);
        let rgba = engine.step_and_render(0.033);
        assert_eq!(rgba.len(), 240 * 180 * 4);

        let lit_pixels = rgba
            .chunks_exact(4)
            .filter(|px| px[0] > 10 || px[1] > 10 || px[2] > 10)
            .count();
        assert!(
            lit_pixels > 500,
            "Preset {preset:?} produced too few lit pixels ({lit_pixels})"
        );
    }
}

#[test]
fn renders_all_test_patterns_and_modes() {
    let mut engine = ScanimateEngine::new(200, 150);
    for pat in [
        TestPattern::DolphinBadge,
        TestPattern::StackedTitle,
        TestPattern::CalibrationGrid,
        TestPattern::WaveRings,
    ] {
        engine.load_test_pattern(pat);
        for mode in [
            RenderMode::Scanimate,
            RenderMode::RuttEtra,
            RenderMode::Hybrid,
        ] {
            engine.params_mut().render_mode = mode;
            let rgba = engine.step_and_render(0.016);
            assert_eq!(rgba.len(), 200 * 150 * 4);
            assert!(rgba.chunks_exact(4).all(|px| px[3] == 255));
        }
    }
}

#[test]
fn animated_gif_roundtrip_and_export() {
    let w = 16u16;
    let h = 12u16;
    let frame_r = [240, 20, 20, 255].repeat(usize::from(w) * usize::from(h));
    let frame_g = [20, 240, 20, 255].repeat(usize::from(w) * usize::from(h));
    let frame_b = [20, 20, 240, 255].repeat(usize::from(w) * usize::from(h));

    let gif_bytes = encode_gif(w, h, &[(&frame_r, 8), (&frame_g, 8), (&frame_b, 8)])
        .expect("GIF encoding should succeed");
    assert!(gif_bytes.starts_with(b"GIF89a"));

    let decoded = decode_bytes(&gif_bytes).expect("GIF decoding should succeed");
    assert_eq!(decoded.width, u32::from(w));
    assert_eq!(decoded.height, u32::from(h));
    assert_eq!(decoded.frame_count(), 3);
    assert_eq!(decoded.frame_index_at(0.0), 0);
    assert_eq!(decoded.frame_index_at(90.0), 1);
    assert_eq!(decoded.frame_index_at(170.0), 2);

    let mut engine = ScanimateEngine::new(160, 120);
    engine.load_media(decoded);
    engine.apply_preset(PresetId::DolphinBroadcast);
    let exported = engine
        .export_animated_gif(120, 90, 6, 10)
        .expect("Engine animated GIF export should succeed");
    assert!(exported.starts_with(b"GIF89a"));
    let redecoded = decode_bytes(&exported).expect("Exported GIF should decode cleanly");
    assert_eq!(redecoded.frame_count(), 6);
    assert_eq!(redecoded.width, 120);
    assert_eq!(redecoded.height, 90);
}

#[test]
fn decodes_jpeg_and_png_uploads() {
    let jpeg = decode_bytes(TINY_1X1_JPEG).expect("JPEG decode should succeed");
    assert_eq!(jpeg.width, 1);
    assert_eq!(jpeg.height, 1);
    assert_eq!(jpeg.frame_count(), 1);
    assert_eq!(jpeg.frames[0].rgba.len(), 4);

    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, 8, 8);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("header");
        let data = [200u8, 120, 50, 255].repeat(64);
        writer.write_image_data(&data).expect("pixels");
    }

    let media = decode_bytes(&png_bytes).expect("PNG decode should succeed");
    assert_eq!(media.width, 8);
    assert_eq!(media.height, 8);
    assert_eq!(media.frame_count(), 1);
}

#[test]
fn waveform_bounds_and_colorizer_modes() {
    for wf in [
        Waveform::Sine,
        Waveform::Triangle,
        Waveform::Sawtooth,
        Waveform::Square,
        Waveform::HarmonicFold,
    ] {
        for i in -20..=20 {
            let v = wf.sample(i as f32 * 0.13);
            assert!(
                (-1.001..=1.001).contains(&v),
                "Waveform {wf:?} out of bounds: {v}"
            );
        }
    }

    let mut engine = ScanimateEngine::new(160, 120);
    for mode in [
        ColorizerMode::Original,
        ColorizerMode::Dolphin70s,
        ColorizerMode::ElectricNeon,
        ColorizerMode::PhosphorP31,
        ColorizerMode::PhosphorAmber,
        ColorizerMode::RainbowCycle,
        ColorizerMode::Custom,
    ] {
        let mut params = ScanimateParams::preset(PresetId::DolphinBroadcast);
        params.colorizer_mode = mode;
        engine.set_params(params);
        let rgba = engine.step_and_render(0.05);
        assert_eq!(rgba.len(), 160 * 120 * 4);
    }
}
