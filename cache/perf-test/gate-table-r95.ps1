# Portes completes pour le dump de table du rapporteur (deux saveurs, comme d'habitude).
$ErrorActionPreference = 'Continue'
$eng = 'D:\Grand Theft Auto VI\sdk\Engine'
$log = 'D:\Grand Theft Auto VI\cache\perf-test\portes-table-r95.log'
Set-Content -LiteralPath $log -Value "=== debut $(Get-Date -Format o)"
function Gate($name, $cmd) {
    Add-Content -LiteralPath $log -Value "--- $name"
    $out = & $cmd 2>&1 | Out-String
    Add-Content -LiteralPath $log -Value $out
    Add-Content -LiteralPath $log -Value "--- $name code $LASTEXITCODE"
}
Set-Location $eng
Gate 'fmt'          { cargo fmt --all -- --check }
Gate 'clippy'       { cargo clippy --workspace --all-targets -- -D warnings }
Gate 'tests'        { cargo test --workspace }
Gate 'clippy-diag'  { cargo clippy --workspace --all-targets --features diagnostics -- -D warnings }
Gate 'tests-diag'   { cargo test --workspace --features diagnostics }
Add-Content -LiteralPath $log -Value "=== fin $(Get-Date -Format o)"
