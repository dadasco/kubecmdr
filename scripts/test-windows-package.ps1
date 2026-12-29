# Exercise the release build and installation paths without exposing signing inputs.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($env:GITHUB_EVENT_NAME -ne 'pull_request' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:KUBECMDR_DESKTOP_OAUTH_JSON) {
    throw 'Windows package tests require a disposable hosted PR job without a Desktop client'
}

pwsh -NoProfile -File "$PSScriptRoot/windows-signature.test.ps1"
if ($LASTEXITCODE -ne 0) { throw 'Signing policy tests failed' }
node --test scripts/check-windows-binary.test.mjs scripts/gpui-windows.test.mjs scripts/windows-distribution.test.mjs scripts/windows-embedded.test.mjs experiments/gpui-pods/tests/notices.test.mjs
if ($LASTEXITCODE -ne 0) { throw 'GPUI packaging tests failed' }

$env:ARTIFACT_KIND = 'unsigned'
$env:RUSTC_WRAPPER = $null
node "$PSScriptRoot/ci-tool.mjs" cargo-auditable
if ($LASTEXITCODE -ne 0) { throw 'Missing pinned cargo-auditable' }
$env:PATH = "$(Resolve-Path target/tools/bin);$env:PATH"
cargo fetch --locked
if ($LASTEXITCODE -ne 0) { throw 'Application inventory fetch failed' }
cargo fetch --locked --manifest-path experiments/gpui-pods/Cargo.toml
if ($LASTEXITCODE -ne 0) { throw 'GPUI fetch failed' }
$version = (Get-Content -Raw package.json | ConvertFrom-Json).version
& "$PSScriptRoot/build-windows-gpui.ps1"
node "$PSScriptRoot/gpui-windows.mjs" bundle
if ($LASTEXITCODE -ne 0) { throw 'Unsigned GPUI bundling failed' }
& "$PSScriptRoot/verify-windows.ps1" -Version $version
node "$PSScriptRoot/gpui-windows.mjs" finish
if ($LASTEXITCODE -ne 0) { throw 'Windows compiler evidence failed' }
node "$PSScriptRoot/supply.mjs" --evidence target/compiler --out target/supply --desktop target/windows
if ($LASTEXITCODE -ne 0) { throw 'Windows package inventory rehearsal failed' }
'Unsigned Windows GPUI portable launch, NSIS installation, installed launch and removal passed'
