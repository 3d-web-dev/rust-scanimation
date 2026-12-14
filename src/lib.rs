//! `rust-scanimation`: An analog video scan processor inspired by Computer Image
//! Corporation's **Scanimate** (1969) and the **Rutt/Etra Video Synthesizer** (1973).
//!
//! Designed to compile cleanly to `wasm32-unknown-unknown` for real-time interactive
//! 60 FPS browser execution as well as native Rust usage and testing.

pub mod colorizer;
pub mod engine;
pub mod media;
pub mod params;
pub mod patterns;

pub use engine::ScanimateEngine;
pub use media::{
    MediaError, SourceFrame, SourceMedia, decode_bytes, encode_gif, resize_rgba_bilinear,
};
pub use params::{
    ColorizerMode, EdgeMode, OscTarget, Oscillator, PresetId, RampMode, RenderMode,
    ScanimateParams, Waveform,
};
pub use patterns::{TestPattern, generate_test_pattern};
