#!/bin/bash
# Called only by the protected macos-release job on a disposable Apple Silicon runner.
set -euo pipefail
set +x
umask 077
cd "$(dirname "$0")/.."
cert=${MACOS_CERTIFICATE_BASE64:?Missing Developer ID certificate}
password=${MACOS_CERTIFICATE_PASSWORD:?Missing certificate password}
unset MACOS_CERTIFICATE_BASE64 MACOS_CERTIFICATE_PASSWORD
node scripts/gpui-macos-release.mjs check
[[ ${MACOS_TEAM_ID:-} =~ ^[A-Z0-9]{10}$ ]]
[[ ${MACOS_SIGNING_IDENTITY:-} == "Developer ID Application: "*" ($MACOS_TEAM_ID)" ]]
[[ ${RUNNER_ENVIRONMENT:-} == github-hosted && -n ${RUNNER_TEMP:-} ]]
[[ ${VERSION:-} =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
[[ "$VERSION" == "$(node -p "require('./package.json').version")" ]]

tmp=$(mktemp -d "$RUNNER_TEMP/gpui-sign.XXXXXX")
keychain="$tmp/signing.keychain-db"
cleanup() {
  rm -f "$tmp/certificate.p12"
  if [[ -f "$keychain" ]]; then security delete-keychain "$keychain"; fi
  rmdir "$tmp"
}
trap cleanup EXIT
pass=$(openssl rand -hex 32)
printf %s "$cert" | base64 -D > "$tmp/certificate.p12"
unset cert
security create-keychain -p "$pass" "$keychain"
security unlock-keychain -p "$pass" "$keychain"
security import "$tmp/certificate.p12" -k "$keychain" -P "$password" -T /usr/bin/codesign
unset password
rm -f "$tmp/certificate.p12"
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$pass" "$keychain" >/dev/null
unset pass

umask 022
bundle=target/release/bundle
app="$bundle/macos/kubecmdr.app"
image="$bundle/dmg/kubecmdr_${VERSION}_aarch64.dmg"
sign=(codesign --force --timestamp --keychain "$keychain" --sign "$MACOS_SIGNING_IDENTITY")
"${sign[@]}" --options runtime "$app"
codesign --verify --deep --strict "$app"
mkdir "$bundle/dmg" "target/macos-private/volume"
ditto "$app" "target/macos-private/volume/kubecmdr.app"
ln -s /Applications "target/macos-private/volume/Applications"
hdiutil create -quiet -volname kubecmdr -fs HFS+ -format UDZO -srcfolder "target/macos-private/volume" "$image"
"${sign[@]}" "$image"
bash scripts/verify-gpui-signature.sh signed
printf 'sha256=%s\n' "$(shasum -a 256 "$image" | cut -d ' ' -f1)" >> "$GITHUB_OUTPUT"
