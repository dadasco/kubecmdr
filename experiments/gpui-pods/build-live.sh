#!/usr/bin/env bash
# Compatibility entry point for the original preview commands.
set -euo pipefail
cd "$(dirname "$0")"
exec node ../../scripts/build-gpui.mjs "$@"
