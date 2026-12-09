# rust-scanimation — Scanimate & Rutt/Etra Analog Video Synthesizer (Rust + WASM)

An interactive **analog video scan processor** built in **Rust + WebAssembly** and ready to deploy on **GitHub Pages**.

Inspired by Computer Image Corporation's **Scanimate** (1969), **Dolphin Productions'** 1970s broadcast reels, and the **Rutt/Etra Video Synthesizer** (1973), as explored in Derek Holzer's paper *"In Search of the Plastic Image: a Media Archaeology of Scan Processing"* ([ACM DOI 10.1145/3539218](https://dl.acm.org/doi/fullHtml/10.1145/3539218)).

## Features

- **Upload GIF (animated or static), JPEG, PNG, or WebP**: Decoded directly in Rust/WASM (`gif`, `zune-jpeg`, `png`) with full multi-frame GIF playback, speed control, and frame scrubbing, plus drag-and-drop onto the CRT monitor.
- **Built-in Kodalith Light-Table Artwork & Live Text Card Generator**: Experiment immediately with 4 built-in 1970s test patterns or type multi-line titles to project onto the virtual light table.
- **Dual Scan-Processing Pipelines**:
  - **Scanimate Mode**: Continuous CRT deflection warping (X/Y bias & gain, 3D pitch/yaw/roll perspective, shear, keystone, magnetic barrel/pinch, NTSC chroma fringing).
  - **Rutt/Etra Mode ("Vasulka Effect")**: Discrete horizontal electron-beam scanlines displaced in Y/Z by input luminance (`Y_out = Y_ramp + k · I(x, y)`) with 3D perspective and optional wireframe mesh.
  - **Hybrid Mode**: Combines both engines simultaneously.
- **Phase-Locked Deflection Oscillators (OSC A & B)**: 5 analog waveforms (`Sine`, `Triangle`, `Sawtooth`, `Square`, `Harmonic Fold`) patchable to `V→X`, `H→Y`, `H→X`, `V→Y`, `Radial Spiral`, `Size Pulse`, and `Luma Z-Mod`.
- **Raster Sectioning & Ramp/Crawl Generators**: Slice the raster into 1–5 independent horizontal bands with spread, alternating counter-swing, twist, and phase stagger, plus triggerable crawl/tumble/zoom ramps.
- **Analog Luminance Colorizer & CRT Optics**: 7 colorizer banks (including *Dolphin 70s*, *Electric Neon*, *P31 Green*, *Amber*, *Rainbow Cycle*, and a customizable 4-band palette), phosphor persistence trails, separable CRT bloom/halation, scanline grille, and vignette.
- **Export & Recording**: Save PNG snapshots, encode looping animated GIFs directly in Rust/WASM, record live WebM video, and save/load patch JSON files.

## Quick Start (Local Web App)

1. Ensure the `wasm32-unknown-unknown` target is installed:
   ```sh
   rustup target add wasm32-unknown-unknown
   ```
2. Build the WASM module and static bundle into `dist/`:
   ```sh
   bash ./scripts/build-web.sh
   ```
3. Serve `dist/` locally (any static HTTP server works):
   ```sh
   python3 -m http.server 8080 --directory dist
   ```
   Then open `http://localhost:8080`.

## Deploying to GitHub Pages

This repository includes [`.github/workflows/deploy.yml`](.github/workflows/deploy.yml):

1. Push your repository to GitHub on the `main` branch.
2. In your repository **Settings → Pages**, set **Source** to **GitHub Actions**.
3. Every push to `main` runs `cargo fmt`, `cargo clippy`, `cargo test`, compiles the Rust WASM release binary, and deploys `dist/` to GitHub Pages automatically.

## Development & Native CLI

Check formatting, lint, and run tests:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

You can also render a GIF/JPEG/PNG into a Scanimated animated GIF directly from the command line:

```sh
cargo run -- input.jpg output.gif 0
```
