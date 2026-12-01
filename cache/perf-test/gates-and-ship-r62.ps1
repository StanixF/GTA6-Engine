$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'sdk\Engine'
$log = Join-Path $root 'cache\perf-test\gates-and-ship-r62.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$env:RUSTUP_TOOLCHAIN = '1.98.1'

# Item A du plan : livrer la version qui ne compte plus ses lectures d'horloge.
# Le binaire joue (29/11 22:45) porte encore le recensement allume : il paye 23 a
# 36 % de son temps de processeur a ecrire un journal que personne ne relit
# (mesure du 30/11, README 6.3). La correction est au depot depuis `9ad741c` :
# `GTA6_CLOCK_CENSUS=1` est la seule facon de l'allumer.
#
# Pourquoi une deuxieme tentative : la premiere (r60, 1/12 03:21) a echoue a sa
# deuxieme porte. `cargo clippy --workspace --all-targets -- -D warnings` rendait
# 101 sur deux variantes jamais construites, `FenceWait::Verification` et
# `Readback::Probe` : elles ne sont utilisees que par des sites
# `#[cfg(feature = "diagnostics")]`, donc la construction SANS le jeu de
# fonctionnalités de diagnostic les voyait comme du code mort. C'est mon commit du
# 30/11 21:41 qui les a introduites, et je n'avais rejoue que le clippy AVEC
# diagnostics depuis -- la porte de livraison etait donc rouge depuis trente heures
# sans que je le sache. Rien n'a ete livre ce soir-la : la porte a fait son travail.
# La correction est une annotation `cfg_attr`, pas une suppression.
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
Step 'ship-release' { powershell -File (Join-Path $root 'sdk\Tools\Build\build-for-install.ps1') -Configuration release }

$packaged = Join-Path $root 'sdk\Build\package\release\GTA6.exe'
$played = Join-Path $root 'GTA6.exe'
if ($fails.Count -gt 0) {
    Add-Content -Path $log -Value "GATES-FAILED $($fails -join ',') - rien n'est livre"
    exit 1
}
if (-not (Test-Path -LiteralPath $packaged)) { Add-Content -Path $log -Value 'NO-PACKAGED-EXE'; exit 1 }
if ((Get-Item -LiteralPath $packaged).Length -lt 1MB) { Add-Content -Path $log -Value 'PACKAGED-TOO-SMALL'; exit 1 }
$before = (Get-FileHash -Algorithm SHA256 -LiteralPath $played).Hash.ToLower()
$stamp = Get-Date -Format 'yyyyMMdd-HHmm'
$keep = Join-Path $root "sdk\Build\GTA6-livre-$stamp-$($before.Substring(0,16)).exe"
Copy-Item -LiteralPath $played -Destination $keep -Force
Copy-Item -LiteralPath $packaged -Destination $played -Force
$after = (Get-FileHash -Algorithm SHA256 -LiteralPath $played).Hash.ToLower()
Add-Content -Path $log -Value "joue avant $before $((Get-Item -LiteralPath $keep).Length) octets"
Add-Content -Path $log -Value "conserve $keep"
Add-Content -Path $log -Value "livre apres $after $((Get-Item -LiteralPath $played).Length) octets"
if ($before -eq $after) { Add-Content -Path $log -Value 'SAME-EXE-AS-BEFORE - rien n a change, a verifier'; exit 1 }

# Confirmation : une course de 300 s sur le binaire qui vient d'etre livre, SANS
# aucune variable d'environnement. La porte dit deux choses : l'image, et surtout
# zero ligne de recensement dans le journal.
$clone = Join-Path $root 'saves-r62'
if (Test-Path -LiteralPath $clone) { Remove-Item -LiteralPath $clone -Recurse -Force }
Copy-Item -LiteralPath (Join-Path $root 'saves') -Destination $clone -Recurse
$keys = '45:Enter:1.5,75:Enter:1.5,105:Enter:1.5,135:Enter:1.5,160:Enter:1.5'
& (Join-Path $root 'cache\perf-test\run-direct-diag.ps1') -Seconds 300 `
    -Label 'sans-recensement-r62-livre' -Keys $keys -Engine $played `
    -DataDir $clone -CaptureAt @(160, 250)
Add-Content -Path $log -Value "=== confirmation-r62 returned $(Get-Date -Format o)"

$run = Get-ChildItem -LiteralPath (Join-Path $root 'cache\perf-test') -Directory -Filter '2026*-sans-recensement-r62-livre' |
    Sort-Object Name | Select-Object -Last 1
if ($null -eq $run) { Add-Content -Path $log -Value 'NO-CONFIRMATION-RUN'; exit 1 }
Add-Content -Path $log -Value "course $($run.FullName)"
$text = Get-Content -LiteralPath (Join-Path $run.FullName 'stderr.log') -Raw
$census = ([regex]::Matches($text, 'the title reads this clock')).Count
Add-Content -Path $log -Value "lignes de recensement $census (attendu 0)"
Add-Content -Path $log -Value "=== gates-and-ship-r62 done $(Get-Date -Format o)"
if ($census -gt 0) { exit 1 }
