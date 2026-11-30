# Builds the engine for an installation without touching the running launcher
# or the game root. The staged package in sdk\Build\package\<configuration>
# is what the installer copies; the launcher itself is the already built one
# next to this source tree.
param(
    [ValidateSet('release')][string]$Configuration = 'release',
    [string]$OptiScalerDirectory
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
. (Join-Path $PSScriptRoot 'optiscaler.ps1')
$root = Split-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) -Parent
$optiscalerDefinition = Get-OptiScalerDefinition `
    -SourcePath (Join-Path $PSScriptRoot 'optiscaler\source.json')
$optiscalerArtifacts = @(Get-OptiScalerArtifactPaths -Definition $optiscalerDefinition)
$toolchainFile = Join-Path $root 'sdk\rust-toolchain.toml'
if (Test-Path -LiteralPath $toolchainFile -PathType Leaf) {
    $channel = [regex]::Match(
        [System.IO.File]::ReadAllText($toolchainFile),
        '(?m)^\s*channel\s*=\s*"([^"]+)"').Groups[1].Value
    if ($channel) { $env:RUSTUP_TOOLCHAIN = $channel }
}
$env:CARGO_TARGET_DIR = Join-Path $root 'sdk\Build\rust'
$manifest = Join-Path $root 'sdk\Engine\Cargo.toml'

Write-Host "[1/2] GTA VI engine ($Configuration)"
& cargo build --locked --manifest-path $manifest -p gta6 --release
if ($LASTEXITCODE -ne 0) { throw "cargo build exited with code $LASTEXITCODE" }
$engine = Join-Path $root "sdk\Build\rust\$Configuration\GTA6.exe"
if (-not (Test-Path -LiteralPath $engine -PathType Leaf)) {
    throw "GTA6.exe was not produced: $engine"
}

Write-Host '[2/2] Stage the executables and manifest (no publish)'
& (Join-Path $PSScriptRoot 'package.ps1') -Configuration $Configuration -NoPublish `
    -RustExecutable $engine -NativeDirectory $root -OptiScalerDirectory $OptiScalerDirectory
if (-not $?) { throw 'Packaging failed.' }

$staging = Join-Path $root "sdk\Build\package\$Configuration"
$required = @('GTA6.exe', 'Launcher.exe', 'build-info.json') + $optiscalerArtifacts + @(
    'licenses\GPL-3.0.txt',
    'licenses\MIT.txt'
)
foreach ($name in $required) {
    if (-not (Test-Path -LiteralPath (Join-Path $staging $name) -PathType Leaf)) {
        throw "Missing staged $name in $staging"
    }
}
Write-Host "Install staging ready: $staging"
exit 0
