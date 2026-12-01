$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'sdk\Engine'
$log = Join-Path $root 'cache\perf-test\gates-r73.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$env:RUSTUP_TOOLCHAIN = '1.98.1'

# Meme regle qu'a r71 : les portes se jouent dans les DEUX saveurs. Le patch r73 touche le
# chemin de livraison (texture.rs, hors banc) — une porte qui ne tombe qu'en saveur diagnostique
# ne prive rien (lecon r60, porte rouge 30 h).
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
Add-Content -Path $log -Value "=== gates-r73 done $(Get-Date -Format o)"
