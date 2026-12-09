//! Optional CLI utility for testing the scan-processing engine natively
//! or batch-rendering a GIF/JPEG/PNG into a Scanimated animated GIF.

use std::env;
use std::fs;
use std::process;

use rust_scanimation::{PresetId, ScanimateEngine, decode_bytes};

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("rust-scanimation — Analog Video Scan Processor (Scanimate & Rutt/Etra)");
        eprintln!();
        eprintln!("Web UI (WASM): run `./scripts/build-web.sh` and open `dist/` via HTTP.");
        eprintln!();
        eprintln!("CLI usage: cargo run -- <input.gif|jpg|png> <output.gif> [preset_id 0..7]");
        return;
    }

    let input_path = &args[1];
    let output_path = &args[2];
    let preset_id = args
        .get(3)
        .and_then(|s| s.parse::<u32>().ok())
        .map(PresetId::from_u32)
        .unwrap_or(PresetId::DolphinBroadcast);

    let bytes = match fs::read(input_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Error reading {input_path}: {e}");
            process::exit(1);
        }
    };

    let media = match decode_bytes(&bytes) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("Error decoding {input_path}: {e}");
            process::exit(1);
        }
    };

    let mut engine = ScanimateEngine::new(480, 360);
    engine.load_media(media);
    engine.apply_preset(preset_id);

    let gif_bytes = match engine.export_animated_gif(360, 270, 36, 15) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Error encoding GIF: {e}");
            process::exit(1);
        }
    };

    if let Err(e) = fs::write(output_path, &gif_bytes) {
        eprintln!("Error writing {output_path}: {e}");
        process::exit(1);
    }

    println!(
        "Rendered {} bytes to {output_path} using preset {:?}",
        gif_bytes.len(),
        preset_id
    );
}
