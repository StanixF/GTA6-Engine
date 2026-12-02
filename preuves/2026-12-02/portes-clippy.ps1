$root = 'D:\Grand Theft Auto VI'
$log = Join-Path $root 'preuves\2026-12-02\portes-clippy.log'
$env:CARGO_TARGET_DIR = Join-Path $root 'sdk\Build\rust'
Set-Location (Join-Path $root 'sdk\Engine')
Add-Content -Path $log ("DEBUT  " + (Get-Date -Format 'o'))
$res = @()
& cargo clippy --workspace --all-targets -- -D warnings >> $log 2>&1
$res += 'clippy workspace = ' + $LASTEXITCODE
& cargo clippy -p gta6 --profile diag --features diagnostics -- -D warnings >> $log 2>&1
$res += 'clippy diag = ' + $LASTEXITCODE
& cargo clippy -p gta6-graphics --features diagnostics -- -D warnings >> $log 2>&1
$res += 'clippy graphics diag = ' + $LASTEXITCODE
foreach ($r in $res) { Add-Content -Path $log $r }
