#!/bin/bash
# Require the configured Developer ID team on both layers, before and after stapling.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ ${MACOS_TEAM_ID:-} =~ ^[A-Z0-9]{10}$ ]]
[[ ${VERSION:-} =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
[[ "$VERSION" == "$(node -p "require('./package.json').version")" ]]
app=target/release/bundle/macos/kubecmdr.app
image="target/release/bundle/dmg/kubecmdr_${VERSION}_aarch64.dmg"
requirement="anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"$MACOS_TEAM_ID\""
codesign --verify --strict --deep -R="$requirement" "$app"
codesign --verify --strict -R="$requirement" "$image"
flags=$(codesign --display --verbose=4 "$app" 2>&1)
[[ "$flags" == *"(runtime)"* ]]
[[ "$flags" == *"Timestamp="* ]]
image_flags=$(codesign --display --verbose=4 "$image" 2>&1)
[[ "$image_flags" == *"Timestamp="* ]]
case "${1:-}" in
  signed) ;;
  notarized)
    xcrun stapler validate "$image"
    spctl --assess --type open --context context:primary-signature "$image"
    spctl --assess --type execute "$app"
    ;;
  *) exit 1 ;;
esac
