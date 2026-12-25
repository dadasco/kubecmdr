#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
cargo build --locked --release
cargo fetch --locked --target wasm32-unknown-unknown
fonts=("$CARGO_HOME"/registry/src/*/cosmic-text-0.19.0/fonts)
export POD_FONT="${fonts[0]}/Inter-Regular.ttf"
cargo build --release --locked --target wasm32-unknown-unknown
site="$CARGO_TARGET_DIR/pods-web"
wasm-bindgen --target web --out-dir "$site" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/gpui-pods.wasm"
cp ../../src/port-side.svg "$site/favicon.svg"
cp web/* "${fonts[0]}/Inter-LICENSE" ../../node_modules/lucide-react/LICENSE "$site/"
