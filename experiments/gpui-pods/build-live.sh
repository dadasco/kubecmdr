#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
features=live
if [[ "${GPUI_YAML_EDITS:-}" == 1 ]]; then features=yaml-edits; fi
if [[ "${GPUI_WORKLOAD_ACTIONS:-}" == 1 ]]; then features="$features,workload-actions"; fi
if [[ "${GPUI_POD_SHELLS:-}" == 1 ]]; then features="$features,pod-shells"; fi
if [[ "${GPUI_PORT_FORWARDS:-}" == 1 ]]; then features="$features,port-forwards"; fi
if [[ "${GPUI_POD_FILES:-}" == 1 ]]; then features="$features,pod-files"; fi
if [[ "${GPUI_VOLUME_BROWSER:-}" == 1 ]]; then features="$features,volume-browser"; fi
if [[ "${1:-}" != web ]]; then
  cargo build --release --locked --features "$features" --bin kubecmdr-gpui
fi
if [[ "${1:-}" != desktop ]]; then
  cargo fetch --locked --target wasm32-unknown-unknown
  fonts=("$CARGO_HOME"/registry/src/*/cosmic-text-0.19.0/fonts)
  export POD_MONO_FONT="${fonts[0]}/FiraMono-Medium.ttf"
  export POD_FONT="${fonts[0]}/Inter-Regular.ttf"
  cargo build --release --locked --features "$features" --bin kubecmdr-gpui --target wasm32-unknown-unknown
  ../../node_modules/.bin/tsc --noEmit -p live-web
  node bundle.mjs
  wasm-bindgen --out-name gpui-pods --target web --no-typescript --out-dir ../../dist/gpui/assets "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/kubecmdr-gpui.wasm"
  if [[ "${GPUI_POD_SHELLS:-}" == 1 ]]; then
    cp "${fonts[0]}/FiraMono-LICENSE" ../../dist/gpui/assets/
  fi
  cp "${fonts[0]}/Inter-LICENSE" ../../node_modules/lucide-react/LICENSE ../../dist/gpui/assets/
fi
