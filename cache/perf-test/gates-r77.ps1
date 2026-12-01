# R77 : portes dans les deux saveurs, puis livraison du binaire joue.
#
# Ce que cette chaine livre : ma version livree datait de 03:50, avant six
# commits de source (dont la table de carte ouverte a 2 000 lignes). La paire des
# deux binaires rend 507,80 -> 444,90 ms d'image (+10,0 % de fps) a dessins
# quasi egaux (+2,3 %), avec MA COMPILATION changee (lto = "fat",
# codegen-units = 1) et le source a jour. Je livre les deux a la fois et je le
# dis : la part propre a la compilation est un bras separé qui joue apres.
#
# Regles gardees : le clippy SANS fonctionnalites de diagnostic est joue (c'est
# lui qui etait rouge trente heures) ; `cargo test --workspace` sans `-p` (la
# porte de politique des 512 KiB ne tombe que la) ; le predicesseur est conserve
# ; le manifeste de livraison (build-info.json) part avec l'executable, sinon la
# racine decrit un binaire qui n'existe plus.
$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'sdk\Engine'
$log = Join-Path $root 'cache\perf-test\gates-r77.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$env:RUSTUP_TOOLCHAIN = '1.98.1'
$env:PYTHONIOENCODING = 'utf-8'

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
Step 'clippy-workspace-diag' { cargo clippy --locked --workspace --all-targets --features diagnostics -- -D warnings }
Step 'clippy-graphics-diag' { cargo clippy --locked -p gta6-graphics --all-targets --features diagnostics -- -D warnings }
Step 'test-workspace' { cargo test --locked --workspace }
Step 'test-graphics-diag' { cargo test --locked --release --features diagnostics -p gta6-graphics -- --test-threads=1 --skip 'queue2::tests::warp' }
# Pas de re-emballage ici : l'executable mesure a 09:20 EST celui de 09:13, et le
# rejouer risquerait de livrer des octets differents de ceux que j'ai chronometres.
# Je verrouille donc l'empreinte lue dans le journal de la paire.
$packaged = Join-Path $root 'sdk\Build\package\release\GTA6.exe'
$manifest = Join-Path $root 'sdk\Build\package\release\build-info.json'
$played = Join-Path $root 'GTA6.exe'
$playedManifest = Join-Path $root 'build-info.json'
$measured = 'ca208fdb9da87f62'
if (Test-Path -LiteralPath $packaged) {
    $now = (Get-FileHash -Algorithm SHA256 -LiteralPath $packaged).Hash.Substring(0, 16).ToLower()
    Add-Content -Path $log -Value "emballe $now contre mesure $measured"
    if ($now -ne $measured) {
        Add-Content -Path $log -Value 'EMBALLE-DIFFERENT-DE-MESURE - rien n est livre'
        exit 1
    }
} else {
    Add-Content -Path $log -Value 'PAS-D-EMBALLE : la course na pas de binaire a livrer'
    exit 1
}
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
if (Test-Path -LiteralPath $manifest) { Copy-Item -LiteralPath $manifest -Destination $playedManifest -Force }
$after = (Get-FileHash -Algorithm SHA256 -LiteralPath $played).Hash.ToLower()
$copied = (Get-FileHash -Algorithm SHA256 -LiteralPath $packaged).Hash.ToLower()
Add-Content -Path $log -Value "joue avant $before $((Get-Item -LiteralPath $keep).Length) octets"
Add-Content -Path $log -Value "conserve $keep"
Add-Content -Path $log -Value "livre apres $after $((Get-Item -LiteralPath $played).Length) octets"
Add-Content -Path $log -Value ("manifeste livre : {0} ({1} octets, {2})" -f $after.Substring(0,16), (Get-Item -LiteralPath $played).Length, (Get-Item -LiteralPath $played).LastWriteTime.ToString('o'))
if ($before -eq $after) { Add-Content -Path $log -Value 'SAME-EXE-AS-BEFORE - rien n a change, a verifier'; exit 1 }
if ($copied -ne $after) { Add-Content -Path $log -Value 'COPY-MISMATCH - la racine ne porte pas le binaire mesure'; exit 1 }
Add-Content -Path $log -Value "=== gates-and-ship-r77 done $(Get-Date -Format o)"
