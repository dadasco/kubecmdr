#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/.."
if [[ $(uname -sm) != "Darwin arm64" ]]; then
  echo "Build the Apple Silicon installer on an arm64 Mac." >&2
  exit 1
fi

# Release preparation only. Signing and notarization use separate credentials.
[[ $# == 0 ]] || { echo "Unexpected Mac packaging arguments" >&2; exit 1; }
node scripts/restrictions.mjs --check-macos
node scripts/check-desktop-oauth.mjs
exec node scripts/gpui-macos-release.mjs build
