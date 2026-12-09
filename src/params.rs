//! Control parameters, oscillator patch definitions, and curated presets
//! for the Scanimate / Rutt-Etra analog video synthesizer.

/// Primary scan-processing render pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum RenderMode {
    /// Continuous analog CRT deflection (Scanimate style).
    Scanimate = 0,
    /// Discrete horizontal scanlines displaced by luminance (Rutt/Etra "Vasulka effect").
    RuttEtra = 1,
    /// Composite of continuous Scanimate deflection + glowing Rutt/Etra scanline relief.
    Hybrid = 2,
}

impl RenderMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::RuttEtra,
            2 => Self::Hybrid,
            _ => Self::Scanimate,
        }
    }
}

/// Analog oscillator waveform shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Waveform {
    Sine = 0,
    Triangle = 1,
    Sawtooth = 2,
    Square = 3,
    HarmonicFold = 4,
}

impl Waveform {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Triangle,
            2 => Self::Sawtooth,
            3 => Self::Square,
            4 => Self::HarmonicFold,
            _ => Self::Sine,
        }
    }

    /// Evaluate waveform at phase `p` (in full cycles, any real number) returning `[-1.0, 1.0]`.
    #[inline]
    pub fn sample(self, p: f32) -> f32 {
        let frac = p - p.floor(); // [0.0, 1.0)
        match self {
            Self::Sine => (frac * std::f32::consts::TAU).sin(),
            Self::Triangle => {
                if frac < 0.25 {
                    frac * 4.0
                } else if frac < 0.75 {
                    2.0 - frac * 4.0
                } else {
                    frac * 4.0 - 4.0
                }
            }
            Self::Sawtooth => frac * 2.0 - 1.0,
            Self::Square => {
                // Soft-edged analog comparator square wave
                let s = (frac * std::f32::consts::TAU).sin();
                (s * 6.0).tanh()
            }
            Self::HarmonicFold => {
                let s = (frac * std::f32::consts::TAU).sin();
                (s * 2.2).sin()
            }
        }
    }
}

/// Destination patch point for an analog deflection oscillator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum OscTarget {
    /// Disabled / unpatched.
    Off = 0,
    /// Vertical ramp modulates horizontal deflection (classic liquid flag / Dolphin wave).
    VertToX = 1,
    /// Horizontal ramp modulates vertical deflection (undulating ribbon).
    HorizToY = 2,
    /// Horizontal ramp modulates horizontal deflection (compression ripples).
    HorizToX = 3,
    /// Vertical ramp modulates vertical deflection (vertical accordion).
    VertToY = 4,
    /// Radial / magnetic coil spiral swirl.
    RadialSpiral = 5,
    /// Breathing scale / zoom modulation.
    SizePulse = 6,
    /// Z-axis electron beam intensity modulation.
    LumaZ = 7,
}

impl OscTarget {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::VertToX,
            2 => Self::HorizToY,
            3 => Self::HorizToX,
            4 => Self::VertToY,
            5 => Self::RadialSpiral,
            6 => Self::SizePulse,
            7 => Self::LumaZ,
            _ => Self::Off,
        }
    }
}

/// Phase-locked analog deflection oscillator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oscillator {
    pub waveform: Waveform,
    pub target: OscTarget,
    /// Spatial frequency (cycles across screen), `0.1..=12.0`.
    pub frequency: f32,
    /// Modulation depth, `0.0..=1.0`.
    pub amplitude: f32,
    /// Temporal drift / crawl speed (cycles/sec), `-4.0..=4.0`.
    pub speed: f32,
}

impl Default for Oscillator {
    fn default() -> Self {
        Self {
            waveform: Waveform::Sine,
            target: OscTarget::VertToX,
            frequency: 2.0,
            amplitude: 0.12,
            speed: 0.75,
        }
    }
}

/// Edge behavior when deflected beam leaves the source artwork frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum EdgeMode {
    /// Beam blanks outside artwork (classic dark studio light-table look).
    Blank = 0,
    /// Seamless wrap-around (classic endless crawl / tile).
    Wrap = 1,
    /// Mirror reflection at boundaries.
    Mirror = 2,
}

impl EdgeMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Wrap,
            2 => Self::Mirror,
            _ => Self::Blank,
        }
    }
}

/// Luminance-to-chroma analog colorizer preset/mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum ColorizerMode {
    /// Preserve original uploaded image colors.
    Original = 0,
    /// Dolphin Productions 1970s broadcast palette (cobalt -> magenta -> orange -> gold -> white).
    Dolphin70s = 1,
    /// Electric Company neon palette (indigo -> cyan -> hot pink -> yellow).
    ElectricNeon = 2,
    /// Rutt/Etra P31 oscilloscope green phosphor.
    PhosphorP31 = 3,
    /// Vintage warm amber CRT phosphor.
    PhosphorAmber = 4,
    /// Animated rainbow chroma sweep across luminance levels.
    RainbowCycle = 5,
    /// User-defined 4-band colorizer stops.
    Custom = 6,
}

impl ColorizerMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Dolphin70s,
            2 => Self::ElectricNeon,
            3 => Self::PhosphorP31,
            4 => Self::PhosphorAmber,
            5 => Self::RainbowCycle,
            6 => Self::Custom,
            _ => Self::Original,
        }
    }
}

/// Ramp / Crawl generator envelope behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum RampMode {
    Off = 0,
    Loop = 1,
    PingPong = 2,
    OneShot = 3,
}

impl RampMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Loop,
            2 => Self::PingPong,
            3 => Self::OneShot,
            _ => Self::Off,
        }
    }
}

/// Curated presets inspired by Dolphin Productions Scanimate reels and Rutt/Etra works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum PresetId {
    DolphinBroadcast = 0,
    RuttEtraRelief = 1,
    SectionedExplosion = 2,
    LiquidVortex = 3,
    Tumbling3DCard = 4,
    OscilloscopeP31 = 5,
    ElectricRibbonCrawl = 6,
    CleanBypass = 7,
}

impl PresetId {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::RuttEtraRelief,
            2 => Self::SectionedExplosion,
            3 => Self::LiquidVortex,
            4 => Self::Tumbling3DCard,
            5 => Self::OscilloscopeP31,
            6 => Self::ElectricRibbonCrawl,
            7 => Self::CleanBypass,
            _ => Self::DolphinBroadcast,
        }
    }
}

/// Complete analog synthesizer patch state.
#[derive(Debug, Clone, PartialEq)]
pub struct ScanimateParams {
    // --- Mode ---
    pub render_mode: RenderMode,
    pub edge_mode: EdgeMode,

    // --- Vidicon Input / Kodalith Pre-Processing ---
    pub input_gain: f32,      // 0.2..=3.0
    pub input_contrast: f32,  // 0.2..=3.0
    pub input_threshold: f32, // 0.0..=0.95 (0 = disabled)
    pub input_edge_mix: f32,  // 0.0..=1.0 (Sobel outline boost)
    pub input_invert: bool,
    pub gif_speed: f32, // 0.0..=3.0 (0 = frozen frame)

    // --- Deflection & 3D Perspective (Analog Computer Core) ---
    pub pos_x: f32,       // -1.0..=1.0
    pub pos_y: f32,       // -1.0..=1.0
    pub size_x: f32,      // 0.2..=2.5
    pub size_y: f32,      // 0.2..=2.5
    pub rot_z: f32,       // -180.0..=180.0 degrees
    pub tilt_x: f32,      // -75.0..=75.0 degrees (pitch)
    pub tilt_y: f32,      // -75.0..=75.0 degrees (yaw)
    pub perspective: f32, // 0.0..=1.5
    pub shear_x: f32,     // -1.0..=1.0
    pub shear_y: f32,     // -1.0..=1.0
    pub keystone: f32,    // -0.8..=0.8
    pub barrel: f32,      // -0.8..=0.8 (magnetic pincushion/barrel)

    // --- Phase-Locked Oscillators ---
    pub osc_a: Oscillator,
    pub osc_b: Oscillator,

    // --- Raster Sectioning (Signature Multi-Slice Scanimate Feature) ---
    pub sections: u32,        // 1..=5
    pub section_spread: f32,  // -0.6..=0.6 (vertical explosion gap)
    pub section_swing: f32,   // 0.0..=0.8 (alternating horizontal swing amplitude)
    pub section_twist: f32,   // -45.0..=45.0 (per-slice angle offset)
    pub section_phase: f32,   // 0.0..=1.0 (oscillator phase stagger between slices)
    pub section_speed: f32,   // 0.0..=3.0 (swing oscillation speed)

    // --- Ramp / Crawl Generators ---
    pub ramp_mode: RampMode,
    pub ramp_speed: f32,    // 0.1..=2.0 cycles/sec
    pub crawl_x: f32,       // -1.5..=1.5
    pub crawl_y: f32,       // -1.5..=1.5
    pub auto_spin_y: f32,   // -2.0..=2.0 rev/sec (3D tumble)
    pub auto_zoom: f32,     // -0.8..=0.8

    // --- Rutt/Etra Luma Displacement ("Vasulka Effect") ---
    pub scanline_count: u32,  // 24..=200
    pub luma_disp_y: f32,     // -0.6..=0.6 (vertical/Z beam lift from brightness)
    pub luma_disp_x: f32,     // -0.4..=0.4 (horizontal beam deflection from brightness)
    pub beam_thickness: f32,  // 0.6..=3.5
    pub beam_z_mod: f32,      // 0.0..=1.0 (brightness modulates beam opacity/intensity)
    pub scanline_grid: bool,  // also draw faint vertical mesh connectors

    // --- Analog Colorizer ---
    pub colorizer_mode: ColorizerMode,
    pub colorizer_mix: f32,         // 0.0..=1.0 (blend between original & colorized)
    pub colorizer_phase: f32,       // 0.0..=1.0 (band offset)
    pub colorizer_cycle_speed: f32, // -2.0..=2.0 (animated chroma cycling)
    pub colorizer_bands: [[u8; 3]; 4],

    // --- CRT Phosphor & Rescan Camera Optics ---
    pub persistence: f32,      // 0.0..=0.94 (phosphor trail decay)
    pub bloom: f32,            // 0.0..=1.0 (CRT halation glow)
    pub scanline_grille: f32,  // 0.0..=0.8 (CRT scanline shadow intensity)
    pub chroma_aberration: f32, // 0.0..=1.0 (NTSC RGB convergence offset)
    pub vignette: f32,         // 0.0..=0.8 (CRT bezel shadowing)
}

impl Default for ScanimateParams {
    fn default() -> Self {
        Self::preset(PresetId::DolphinBroadcast)
    }
}

impl ScanimateParams {
    /// Build a curated synthesizer patch preset.
    pub fn preset(id: PresetId) -> Self {
        let base = Self {
            render_mode: RenderMode::Scanimate,
            edge_mode: EdgeMode::Blank,
            input_gain: 1.05,
            input_contrast: 1.15,
            input_threshold: 0.0,
            input_edge_mix: 0.0,
            input_invert: false,
            gif_speed: 1.0,
            pos_x: 0.0,
            pos_y: 0.0,
            size_x: 1.0,
            size_y: 1.0,
            rot_z: 0.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            perspective: 0.65,
            shear_x: 0.0,
            shear_y: 0.0,
            keystone: 0.0,
            barrel: 0.06,
            osc_a: Oscillator {
                waveform: Waveform::Sine,
                target: OscTarget::VertToX,
                frequency: 1.8,
                amplitude: 0.09,
                speed: 0.85,
            },
            osc_b: Oscillator {
                waveform: Waveform::Sine,
                target: OscTarget::HorizToY,
                frequency: 1.2,
                amplitude: 0.05,
                speed: -0.55,
            },
            sections: 1,
            section_spread: 0.0,
            section_swing: 0.0,
            section_twist: 0.0,
            section_phase: 0.25,
            section_speed: 0.7,
            ramp_mode: RampMode::Off,
            ramp_speed: 0.35,
            crawl_x: 0.0,
            crawl_y: 0.0,
            auto_spin_y: 0.0,
            auto_zoom: 0.0,
            scanline_count: 92,
            luma_disp_y: 0.18,
            luma_disp_x: 0.0,
            beam_thickness: 1.4,
            beam_z_mod: 0.85,
            scanline_grid: false,
            colorizer_mode: ColorizerMode::Dolphin70s,
            colorizer_mix: 0.9,
            colorizer_phase: 0.0,
            colorizer_cycle_speed: 0.18,
            colorizer_bands: [
                [18, 12, 86],
                [235, 36, 132],
                [255, 168, 28],
                [255, 248, 212],
            ],
            persistence: 0.62,
            bloom: 0.45,
            scanline_grille: 0.24,
            chroma_aberration: 0.22,
            vignette: 0.25,
        };

        match id {
            PresetId::DolphinBroadcast => base,
            PresetId::RuttEtraRelief => Self {
                render_mode: RenderMode::RuttEtra,
                input_gain: 1.15,
                input_contrast: 1.25,
                size_x: 0.92,
                size_y: 0.92,
                tilt_x: 34.0,
                tilt_y: -22.0,
                perspective: 0.95,
                barrel: 0.0,
                osc_a: Oscillator {
                    waveform: Waveform::Sine,
                    target: OscTarget::VertToX,
                    frequency: 1.4,
                    amplitude: 0.03,
                    speed: 0.4,
                },
                osc_b: Oscillator {
                    waveform: Waveform::Sine,
                    target: OscTarget::Off,
                    frequency: 1.0,
                    amplitude: 0.0,
                    speed: 0.0,
                },
                scanline_count: 84,
                luma_disp_y: 0.34,
                luma_disp_x: 0.02,
                beam_thickness: 1.35,
                beam_z_mod: 0.92,
                colorizer_mode: ColorizerMode::ElectricNeon,
                colorizer_mix: 0.95,
                colorizer_cycle_speed: 0.08,
                persistence: 0.42,
                bloom: 0.55,
                scanline_grille: 0.08,
                chroma_aberration: 0.12,
                vignette: 0.3,
                ..base
            },
            PresetId::SectionedExplosion => Self {
                render_mode: RenderMode::Hybrid,
                size_x: 0.88,
                size_y: 0.88,
                tilt_x: 8.0,
                tilt_y: -10.0,
                osc_a: Oscillator {
                    waveform: Waveform::Sine,
                    target: OscTarget::VertToX,
                    frequency: 2.2,
                    amplitude: 0.06,
                    speed: 1.1,
                },
                osc_b: Oscillator {
                    waveform: Waveform::Triangle,
                    target: OscTarget::HorizToY,
                    frequency: 1.5,
                    amplitude: 0.04,
                    speed: 0.7,
                },
                sections: 4,
                section_spread: 0.14,
                section_swing: 0.24,
                section_twist: 5.5,
                section_phase: 0.28,
                section_speed: 0.85,
                scanline_count: 72,
                luma_disp_y: 0.12,
                colorizer_mode: ColorizerMode::RainbowCycle,
                colorizer_mix: 0.92,
                colorizer_cycle_speed: 0.32,
                persistence: 0.68,
                bloom: 0.52,
                scanline_grille: 0.22,
                chroma_aberration: 0.28,
                ..base
            },
            PresetId::LiquidVortex => Self {
                render_mode: RenderMode::Scanimate,
                edge_mode: EdgeMode::Mirror,
                size_x: 1.05,
                size_y: 1.05,
                barrel: 0.22,
                osc_a: Oscillator {
                    waveform: Waveform::Sine,
                    target: OscTarget::RadialSpiral,
                    frequency: 2.6,
                    amplitude: 0.24,
                    speed: 0.65,
                },
                osc_b: Oscillator {
                    waveform: Waveform::HarmonicFold,
                    target: OscTarget::SizePulse,
                    frequency: 1.5,
                    amplitude: 0.12,
                    speed: -0.45,
                },
                colorizer_mode: ColorizerMode::RainbowCycle,
                colorizer_mix: 0.95,
                colorizer_cycle_speed: 0.42,
                persistence: 0.76,
                bloom: 0.58,
                chroma_aberration: 0.35,
                ..base
            },
            PresetId::Tumbling3DCard => Self {
                render_mode: RenderMode::Scanimate,
                size_x: 0.85,
                size_y: 0.85,
                tilt_x: 18.0,
                perspective: 1.05,
                osc_a: Oscillator {
                    waveform: Waveform::Sine,
                    target: OscTarget::HorizToY,
                    frequency: 1.6,
                    amplitude: 0.06,
                    speed: 0.9,
                },
                osc_b: Oscillator {
                    waveform: Waveform::Sine,
                    target: OscTarget::Off,
                    frequency: 1.0,
                    amplitude: 0.0,
                    speed: 0.0,
                },
                ramp_mode: RampMode::PingPong,
                ramp_speed: 0.28,
                auto_spin_y: 0.38,
                auto_zoom: 0.22,
                colorizer_mode: ColorizerMode::Dolphin70s,
                colorizer_mix: 0.85,
                colorizer_cycle_speed: 0.12,
                persistence: 0.74,
                bloom: 0.5,
                chroma_aberration: 0.25,
                ..base
            },
            PresetId::OscilloscopeP31 => Self {
                render_mode: RenderMode::RuttEtra,
                input_contrast: 1.35,
                input_edge_mix: 0.45,
                tilt_x: 24.0,
                tilt_y: 12.0,
                perspective: 0.8,
                osc_a: Oscillator {
                    waveform: Waveform::Sine,
                    target: OscTarget::LumaZ,
                    frequency: 3.0,
                    amplitude: 0.14,
                    speed: 1.4,
                },
                osc_b: Oscillator {
                    waveform: Waveform::Sine,
                    target: OscTarget::Off,
                    frequency: 1.0,
                    amplitude: 0.0,
                    speed: 0.0,
                },
                scanline_count: 108,
                luma_disp_y: 0.28,
                luma_disp_x: 0.0,
                beam_thickness: 1.15,
                beam_z_mod: 0.95,
                colorizer_mode: ColorizerMode::PhosphorP31,
                colorizer_mix: 1.0,
                colorizer_cycle_speed: 0.0,
                persistence: 0.58,
                bloom: 0.62,
                scanline_grille: 0.05,
                chroma_aberration: 0.0,
                vignette: 0.38,
                ..base
            },
            PresetId::ElectricRibbonCrawl => Self {
                render_mode: RenderMode::Scanimate,
                edge_mode: EdgeMode::Wrap,
                shear_x: 0.24,
                keystone: 0.18,
                osc_a: Oscillator {
                    waveform: Waveform::Triangle,
                    target: OscTarget::VertToX,
                    frequency: 3.0,
                    amplitude: 0.14,
                    speed: 1.2,
                },
                osc_b: Oscillator {
                    waveform: Waveform::Sine,
                    target: OscTarget::HorizToY,
                    frequency: 2.0,
                    amplitude: 0.11,
                    speed: 0.85,
                },
                ramp_mode: RampMode::Loop,
                ramp_speed: 0.25,
                crawl_x: 0.65,
                crawl_y: -0.25,
                colorizer_mode: ColorizerMode::ElectricNeon,
                colorizer_mix: 0.95,
                colorizer_cycle_speed: 0.28,
                persistence: 0.72,
                bloom: 0.52,
                chroma_aberration: 0.32,
                ..base
            },
            PresetId::CleanBypass => Self {
                render_mode: RenderMode::Scanimate,
                edge_mode: EdgeMode::Blank,
                input_gain: 1.0,
                input_contrast: 1.0,
                input_threshold: 0.0,
                input_edge_mix: 0.0,
                input_invert: false,
                gif_speed: 1.0,
                pos_x: 0.0,
                pos_y: 0.0,
                size_x: 1.0,
                size_y: 1.0,
                rot_z: 0.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
                perspective: 0.5,
                shear_x: 0.0,
                shear_y: 0.0,
                keystone: 0.0,
                barrel: 0.0,
                osc_a: Oscillator {
                    target: OscTarget::Off,
                    amplitude: 0.0,
                    ..base.osc_a
                },
                osc_b: Oscillator {
                    target: OscTarget::Off,
                    amplitude: 0.0,
                    ..base.osc_b
                },
                sections: 1,
                section_spread: 0.0,
                section_swing: 0.0,
                section_twist: 0.0,
                section_phase: 0.0,
                section_speed: 0.0,
                ramp_mode: RampMode::Off,
                ramp_speed: 0.3,
                crawl_x: 0.0,
                crawl_y: 0.0,
                auto_spin_y: 0.0,
                auto_zoom: 0.0,
                scanline_count: 96,
                luma_disp_y: 0.0,
                luma_disp_x: 0.0,
                beam_thickness: 1.3,
                beam_z_mod: 0.85,
                scanline_grid: false,
                colorizer_mode: ColorizerMode::Original,
                colorizer_mix: 0.0,
                colorizer_phase: 0.0,
                colorizer_cycle_speed: 0.0,
                persistence: 0.0,
                bloom: 0.0,
                scanline_grille: 0.0,
                chroma_aberration: 0.0,
                vignette: 0.0,
                ..base
            },
        }
    }
}
