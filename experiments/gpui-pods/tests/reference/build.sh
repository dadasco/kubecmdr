#!/usr/bin/env bash
set -euo pipefail
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
node tests/reference/build.mjs
cargo build --example export --locked --release
for count in "$@"; do
 "$CARGO_TARGET_DIR/release/examples/export" "$count" >"$CARGO_TARGET_DIR/pods-ref/pods-$count.json"
done
