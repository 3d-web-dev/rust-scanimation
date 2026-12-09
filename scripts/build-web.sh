#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "Building scanimate-wasm (wasm32-unknown-unknown --release)..."
cargo build --release --target wasm32-unknown-unknown -p scanimate-wasm

rm -rf dist
mkdir -p dist
cp -r web/* dist/
cp target/wasm32-unknown-unknown/release/scanimate_wasm.wasm dist/scanimate_wasm.wasm
touch dist/.nojekyll

echo "Built static site in $ROOT_DIR/dist:"
ls -lh dist/
