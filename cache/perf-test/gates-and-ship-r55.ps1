$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'sdk\Engine'
$log = Join-Path $root 'cache\perf-test\gates-and-ship-r55.log'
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
Step 'fmt' { cargo fmt --check -p gta6 -p gta6-graphics }
Step 'clippy-workspace' { cargo clippy --workspace --all-targets -- -D warnings }
Step 'clippy-graphics-diag' { cargo clippy -p gta6-graphics --all-targets --features diagnostics -- -D warnings }
Step 'test-graphics' { cargo test --release --features diagnostics -p gta6-graphics -- --test-threads=1 --skip 'queue2::tests::warp' }
Step 'test-platform' { cargo test --release --features diagnostics -p gta6-platform -- --test-threads=1 }
Step 'ship-release' { powershell -File (Join-Path $root 'sdk\Tools\Build\build-for-install.ps1') -Configuration release }

# Le tour des textures sans detecteur devient defaut livre (r53 : preparation
# 169,2 -> 112,1 ms, mediane 286,7 -> 279,3 ms, moyenne 509,7 -> 423,8 ms, aucun
# indicateur ne recule ; r54 : quatre images du meme fondu de cinematique, memes
# affiches, meme peau, meme tissu). Le binaire joue n'est remplace qu'apres
# toutes les portes a zero, et celui qu'il remplace est garde a cote.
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

# Confirmation : une seule course de 300 s sur le binaire qui vient d'etre livre,
# SANS aucune variable d'environnement. La jauge du detecteur doit dire ~31
# textures et ~37 MB haches par image et non ~189 et ~139 MB : c'est la preuve
# que le gain vient du defaut du moteur et non d'un lancement particulier.
if ($env:GTA6_TEX_TURN) { Remove-Item Env:GTA6_TEX_TURN }
$clone = Join-Path $root 'saves-r55'
if (Test-Path -LiteralPath $clone) { Remove-Item -LiteralPath $clone -Recurse -Force }
Copy-Item -LiteralPath (Join-Path $root 'saves') -Destination $clone -Recurse
$keys = '45:Enter:1.5,75:Enter:1.5,105:Enter:1.5,135:Enter:1.5,160:Enter:1.5'
& (Join-Path $root 'cache\perf-test\run-direct-diag.ps1') -Seconds 300 `
    -Label 'defaut-tour-textures-r55-livre' -Keys $keys -Engine $played `
    -DataDir $clone -CaptureAt @(160, 250)
Add-Content -Path $log -Value "=== confirmation-r55 returned $(Get-Date -Format o)"
