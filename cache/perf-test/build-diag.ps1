$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$env:RUSTUP_TOOLCHAIN = '1.98.1'
$env:CARGO_TARGET_DIR = Join-Path $root 'sdk\Build\rust-diag'
& cargo build --profile diag --features diagnostics --manifest-path (Join-Path $root 'sdk\Engine\Cargo.toml') -p gta6
if ($LASTEXITCODE -ne 0) { throw "cargo build exited with code $LASTEXITCODE" }
$exe = Join-Path $env:CARGO_TARGET_DIR 'diag\GTA6.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    $found = Get-ChildItem -LiteralPath $env:CARGO_TARGET_DIR -Recurse -Filter 'GTA6.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $found) { throw "diag GTA6.exe not found under $env:CARGO_TARGET_DIR" }
    $exe = $found.FullName
}
Write-Host ("DIAG=" + $exe)
