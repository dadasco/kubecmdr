#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
target=
default=0
for option in "$@"; do
  case "$option" in
    --full)
      if [[ "$default" == 1 ]]; then echo "Duplicate --full" >&2; exit 2; fi
      default=1 ;;
    web|desktop|both|--print-features)
      if [[ -n "$target" ]]; then echo "Choose one target" >&2; exit 2; fi
      target="$option" ;;
    *) echo "Usage: build-live.sh [web|desktop|both|--print-features] [--full]" >&2; exit 2 ;;
  esac
done
target="${target:-both}"
# Resolve options once. Rust and the browser bridge consume the same list.
features=live
add_feature() {
  case "$1" in
    0) ;;
    1) features="$features,$2" ;;
    *) echo "Expected 0 or 1 for $2" >&2; exit 2 ;;
  esac
}
add_feature "${GPUI_YAML_EDITS-$default}" yaml-edits
add_feature "${GPUI_WORKLOAD_ACTIONS-$default}" workload-actions
add_feature "${GPUI_POD_SHELLS-$default}" pod-shells
add_feature "${GPUI_PORT_FORWARDS-$default}" port-forwards
add_feature "${GPUI_POD_FILES-$default}" pod-files
add_feature "${GPUI_VOLUME_BROWSER-$default}" volume-browser
if [[ "$target" == --print-features ]]; then
  echo "$features"
  exit 0
fi
echo "GPUI $target features: $features"
if [[ "$target" != web ]]; then
  cargo build --release --locked --features "$features" --bin kubecmdr-gpui
fi
if [[ "$target" != desktop ]]; then
  cargo fetch --locked --target wasm32-unknown-unknown
  fonts=("$CARGO_HOME"/registry/src/*/cosmic-text-0.19.0/fonts)
  export POD_MONO_FONT="${fonts[0]}/FiraMono-Medium.ttf"
  export POD_FONT="${fonts[0]}/Inter-Regular.ttf"
  cargo build --release --locked --features "$features" --bin kubecmdr-gpui --target wasm32-unknown-unknown
  ../../node_modules/.bin/tsc --noEmit -p live-web
  node bundle.mjs "$features"
  wasm-bindgen --out-name gpui-pods --target web --no-typescript --out-dir ../../dist/gpui/assets "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/kubecmdr-gpui.wasm"
  for notice in "${fonts[0]}/FiraMono-LICENSE" "${fonts[0]}/Inter-LICENSE" assets/Lucide-LICENSE; do
    cp "$notice" "../../dist/gpui/assets/gpui-${notice##*/}.txt"
  done
fi
