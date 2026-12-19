#!/usr/bin/env bash
# No compilation, credentials or profile access.
set -euo pipefail
cd "$(dirname "$0")/.."
unset GPUI_YAML_EDITS GPUI_WORKLOAD_ACTIONS GPUI_POD_FILES GPUI_POD_SHELLS GPUI_PORT_FORWARDS GPUI_VOLUME_BROWSER
profile() { bash build-live.sh --print-features "$@"; }
[[ "$(profile)" == live ]]
[[ "$(GPUI_POD_FILES=1 GPUI_PORT_FORWARDS=1 profile)" == live,port-forwards,pod-files ]]
[[ "$(profile --full)" == live,yaml-edits,workload-actions,pod-shells,port-forwards,pod-files,volume-browser ]]
[[ "$(GPUI_WORKLOAD_ACTIONS=0 GPUI_YAML_EDITS=0 profile --full)" == live,pod-shells,port-forwards,pod-files,volume-browser ]]
if profile --typo 2>/dev/null || profile --full --full 2>/dev/null ||
  GPUI_POD_FILES=yes profile --full 2>/dev/null ||
  GPUI_POD_FILES="" profile --full 2>/dev/null ||
  bash build-live.sh web --print-features >/dev/null 2>&1; then
  echo "unexpected build configuration accepted" >&2
  exit 1
fi
# The desktop preview should launch like the supported Windows GUI.
gui_attribute=$(grep 'windows_subsystem' ../../src-tauri/src/main.rs)
grep -Fxq "$gui_attribute" src/connected_main.rs || {
  echo "Windows desktop launch mode differs from the supported app" >&2
  exit 1
}
echo "GPUI build profiles passed"
