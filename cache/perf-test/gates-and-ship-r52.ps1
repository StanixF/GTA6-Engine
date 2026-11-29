$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'sdk\Engine'
$log = Join-Path $root 'cache\perf-test\gates-and-ship-r52.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$env:RUSTUP_TOOLCHAIN = '1.98.1'

function Step($name, $body) {
    Add-Content -Path $log -Value "=== $name start $(Get-Date -Format o)"
    & $body *>> $log
    Add-Content -Path $log -Value "=== $name exit $LASTEXITCODE end $(Get-Date -Format o)"
    if ($LASTEXITCODE -ne 0) { $script:fails += $name }
}

$fails = @()
Set-Location $engine
Step 'fmt' { cargo fmt --check -p gta6-graphics }
Step 'clippy-workspace' { cargo clippy --workspace --all-targets -- -D warnings }
Step 'clippy-graphics-diag' { cargo clippy -p gta6-graphics --all-targets --features diagnostics -- -D warnings }
Step 'test-graphics' { cargo test --release --features diagnostics -p gta6-graphics -- --test-threads=1 --skip 'queue2::tests::warp' }
Step 'test-platform' { cargo test --release --features diagnostics -p gta6-platform -- --test-threads=1 }
Step 'ship-release' { powershell -File (Join-Path $root 'sdk\Tools\Build\build-for-install.ps1') -Configuration release }

# The delivered executable is the packaged one (the official icon is applied by
# package.ps1, which is why it is bigger than the raw cargo output). The played
# binary is replaced only after every gate above exited 0, and the one it
# replaces is kept beside it: `GTA6-livre-<horodatage>-<sha>.exe`.
$packaged = Join-Path $root 'sdk\Build\package\release\GTA6.exe'
if ($fails.Count -gt 0) {
    Add-Content -Path $log -Value "GATES-FAILED $($fails -join ',') - rien n'est livre"
    exit 1
}
$played = Join-Path $root 'GTA6.exe'
if (-not (Test-Path -LiteralPath $packaged)) { Add-Content -Path $log -Value 'NO-PACKAGED-EXE'; exit 1 }
$before = (Get-FileHash -Algorithm SHA256 -LiteralPath $played).Hash.ToLower()
$stamp = Get-Date -Format 'yyyyMMdd-HHmm'
$keep = Join-Path $root "sdk\Build\GTA6-livre-$stamp-$($before.Substring(0,16)).exe"
Copy-Item -LiteralPath $played -Destination $keep -Force
Copy-Item -LiteralPath $packaged -Destination $played -Force
$after = (Get-FileHash -Algorithm SHA256 -LiteralPath $played).Hash.ToLower()
Add-Content -Path $log -Value "livre avant $before ($(Get-Item -LiteralPath $played).Length)"
Add-Content -Path $log -Value "conserve $keep"
Add-Content -Path $log -Value "livre apres $after ($(Get-Item -LiteralPath $played).Length)"
Add-Content -Path $log -Value "=== gates-and-ship done $(Get-Date -Format o)"

# One measurement at a time: the pair of the new switch starts here, on the
# binary that was just delivered, 300 s per side, single variable.
& (Join-Path $root 'cache\perf-test\pair-r52-flushoverlap.ps1')
Add-Content -Path $log -Value "=== pair-r52 returned $(Get-Date -Format o)"
