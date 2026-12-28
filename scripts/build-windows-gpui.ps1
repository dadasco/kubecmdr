$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# Keep the release client out of bundling, signing and verification.
if ($env:ARTIFACT_KIND -eq 'signed') {
    node "$PSScriptRoot/check-desktop-oauth.mjs"
    if ($LASTEXITCODE -ne 0) { throw 'Invalid Google Desktop OAuth client' }
}
$hash = node "$PSScriptRoot/gpui-windows.mjs" build
if ($LASTEXITCODE -ne 0 -or $hash -isnot [string] -or $hash -cnotmatch '^[a-f0-9]{64}$') {
    throw 'Missing Windows GPUI build evidence'
}
$env:WINDOWS_COMPILE_SHA256 = $hash
"WINDOWS_COMPILE_SHA256=$hash" | Add-Content -LiteralPath $env:GITHUB_ENV
