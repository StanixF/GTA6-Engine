$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'sdk\Engine'
$log = Join-Path $root 'cache\perf-test\gates-r70.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$env:RUSTUP_TOOLCHAIN = '1.98.1'

# Instrument seul (mecanisme de Kyty « demarrer plus tôt », etape 1 : compter le plafond
# avant de construire). `StreamCeil` ne change RIEN au jeu — il ne vit que sous
# `#[cfg(feature = "diagnostics")]` et `GTA6_STREAM_PROBE=1`. Les portes se jouent donc
# dans les DEUX saveurs : une regle ne prouve rien si elle ne tombe que dans la saveur
# construite pour mesurer (lecon r60, porte rouge 30 h).
function Step($name, $body) {
    Add-Content -Path $log -Value "=== $name start $(Get-Date -Format o)"
    & $body *>> $log
    Add-Content -Path $log -Value "=== $name exit $LASTEXITCODE end $(Get-Date -Format o)"
    if ($LASTEXITCODE -ne 0) { $script:fails += $name }
}

$fails = @()
Set-Location $engine
Step 'fmt' { cargo fmt --check --all }
Step 'clippy-workspace' { cargo clippy --locked --workspace --all-targets -- -D warnings }
Step 'clippy-graphics-diag' { cargo clippy --locked -p gta6-graphics --all-targets --features diagnostics -- -D warnings }
Step 'test-workspace' { cargo test --locked --workspace }
Step 'test-graphics-diag' { cargo test --locked --release --features diagnostics -p gta6-graphics -- --test-threads=1 --skip 'queue2::tests::warp' }
Step 'build-diag' { powershell -File (Join-Path $root 'cache\perf-test\build-diag.ps1') }
if ($fails.Count -gt 0) {
    Add-Content -Path $log -Value "GATES-FAILED $($fails -join ',')"
    exit 1
}
$exe = Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.exe'
Add-Content -Path $log -Value ("DIAG " + (Get-FileHash -Algorithm SHA256 -LiteralPath $exe).Hash.ToLower() +
    " " + (Get-Item -LiteralPath $exe).Length + " octets")
Add-Content -Path $log -Value "=== gates-r70 done $(Get-Date -Format o)"
