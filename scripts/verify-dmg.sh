#!/bin/bash
set -euo pipefail

version=$(node -p "require('./package.json').version")
image=${1:?Supply the path to the kubecmdr DMG}
staged="target/release/bundle/macos/kubecmdr.app"
if [[ ${2:-} == --private-review ]]; then
  stage=$(cd "$(dirname "$image")/../../.." && pwd -P)
  [[ "$stage" == "$(pwd -P)"/target/gpui-preview-?????? ]]
  [[ "$image" == "$stage/release/bundle/dmg/kubecmdr_${version}_aarch64.dmg" ]]
  staged="$stage/release/bundle/macos/kubecmdr.app"
fi
(
  cd "$(dirname "$image")"
  shasum -a 256 -c "$(basename "$image").sha256"
)
hdiutil verify "$image"
mount=$(mktemp -d)
trap 'rmdir "$mount"' EXIT
hdiutil attach -nobrowse -readonly -mountpoint "$mount" "$image"
trap 'hdiutil detach "$mount" && rmdir "$mount"' EXIT

app="$mount/kubecmdr.app"
plist="$app/Contents/Info.plist"
[[ $(readlink "$mount/Applications") == /Applications ]]
[[ $(plutil -extract CFBundleIdentifier raw "$plist") == app.kubecmdr.desktop ]]
[[ $(plutil -extract CFBundleShortVersionString raw "$plist") == "$version" ]]
[[ $(plutil -extract LSMinimumSystemVersion raw "$plist") == 13.0 ]]
lipo "$app/Contents/MacOS/kubecmdr-desktop" -verify_arch arm64
codesign --verify --deep --strict --verbose=2 "$app"
# Require the mounted application to match the staged scanner input byte for byte.
node --input-type=module - "$app" "$staged" <<'JS'
import assert from "node:assert/strict";
import { desktopPayload } from "./scripts/restrictions.mjs";
const inspect = path => desktopPayload(path, "aarch64-apple-darwin");
assert.deepEqual(inspect(process.argv[2]), inspect(process.argv[3]));
JS
# Reject source exports and additional executable payloads outside the app.
while IFS= read -r -d '' file; do
  case "${file#"$mount"/}" in
    Applications|.DS_Store|.VolumeIcon.icns|.background/*.png|.background/*.tiff|.background/*.jpg|.fseventsd/*) ;;
    *) echo "Unexpected disk image payload: $file" >&2; exit 1 ;;
  esac
done < <(find "$mount" -path "$app" -prune -o \( -type f -o -type l \) -print0)
