#!/usr/bin/env bash
# Local experiment only. Run from the repository root.
set -euo pipefail
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export CARGO_TARGET_DIR="$PWD/target/lab"
dir=spikes/gpui
manifest="$dir/Cargo.toml"
cargo build --release --locked --manifest-path "$manifest"
cargo fetch --locked --target wasm32-unknown-unknown --manifest-path "$manifest"
# Use the Inter font already included in the locked cosmic-text crate.
fonts=("$CARGO_HOME"/registry/src/*/cosmic-text-0.19.0/fonts)
export LAB_FONT="${fonts[0]}/Inter-Regular.ttf"
test -f "$LAB_FONT"
cargo build --release --locked --manifest-path "$manifest" --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir target/site/lab target/lab/wasm32-unknown-unknown/release/pod-lab.wasm
cp "$dir"/{index.html,lab.css,start.js} target/site/lab/
cp "${fonts[0]}/Inter-LICENSE" target/site/lab/
if [[ "${1:-}" == "--reference" ]]; then
    cargo build --locked --target-dir target/ref --target wasm32-unknown-unknown -p kubecmdr-wasm --release
    wasm-bindgen --target web --out-dir crates/wasm/pkg target/ref/wasm32-unknown-unknown/release/kubecmdr_wasm.wasm
    node "$dir/reference/build.mjs"
    mkdir -p "$dir/reference/icons"
    cp src-tauri/icons/icon.png "$dir/reference/icons/"
    cargo build --manifest-path "$dir/reference/Cargo.toml" --locked --release --target-dir target/reference
fi
