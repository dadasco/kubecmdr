#!/bin/bash
set -euo pipefail
set +x
umask 077
cd "$(dirname "$0")/.."
key=${MACOS_NOTARY_KEY_BASE64:?Missing notarization key}
unset MACOS_NOTARY_KEY_BASE64
node scripts/restrictions.mjs --check-macos
[[ ${RUNNER_ENVIRONMENT:-} == github-hosted && -n ${RUNNER_TEMP:-} ]]
[[ ${MACOS_SIGNED_SHA256:-} =~ ^[a-f0-9]{64}$ ]]
[[ ${MACOS_NOTARY_KEY_ID:-} =~ ^[A-Z0-9]{10}$ ]]
[[ ${MACOS_NOTARY_ISSUER:-} =~ ^[a-fA-F0-9-]{36}$ ]]
bash scripts/verify-gpui-signature.sh signed
image="target/release/bundle/dmg/kubecmdr_${VERSION}_aarch64.dmg"
[[ "$(shasum -a 256 "$image" | cut -d ' ' -f1)" == "$MACOS_SIGNED_SHA256" ]]
tmp=$(mktemp -d "$RUNNER_TEMP/gpui-notary.XXXXXX")
trap 'rm -f "$tmp/key.p8" "$tmp/result.json"; rmdir "$tmp"' EXIT
printf %s "$key" | base64 -D > "$tmp/key.p8"
unset key
xcrun notarytool submit "$image" --key "$tmp/key.p8" --key-id "$MACOS_NOTARY_KEY_ID" \
  --issuer "$MACOS_NOTARY_ISSUER" --wait --output-format json > "$tmp/result.json"
[[ "$(plutil -extract status raw "$tmp/result.json")" == Accepted ]]
[[ "$(shasum -a 256 "$image" | cut -d ' ' -f1)" == "$MACOS_SIGNED_SHA256" ]]
xcrun stapler staple "$image"
bash scripts/verify-gpui-signature.sh notarized
printf 'sha256=%s\n' "$(shasum -a 256 "$image" | cut -d ' ' -f1)" >> "$GITHUB_OUTPUT"
