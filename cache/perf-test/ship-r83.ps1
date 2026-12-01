# R83 : remettre mon regroupement de vidanges a ETEINT dans les reglages livres
# et relivrer un binaire, parce que la confirmation sur le binaire joue a dit
# que l'image ne gagne rien.
#
# r80 (binaire de diagnostic) avait rendu -18,8 % d'image, et j'avais la-dessus
# grave GTA6_FLUSH_OVERLAP=1 dans la table des reglages par defaut. La paire de
# confirmation sur le binaire LIVRE a rendu autre chose : r81b -5,7 % (p ~ 0,30)
# puis r81c +2,3 % (p ~ 1,00), pools sur 36 cases appariees par dessins =
# +0,1 % d'image (19 cases en baisse sur 36, p ~ 0,88). Le mecanisme, lui, tient
# (copies -23,2 %, p < 0,001). Regle de ma methode : je ne livre par defaut que
# ce qui est prouve sur le binaire que le fondateur joue. Le code et le
# commutateur restent, seule la table change.
#
# Cette chaine fait, dans l'ordre :
#   1. les six portes, saveur release ET saveur diagnostics ;
#   2. build-for-install (release) + emballage (icone gravee) + copie a la
#      racine avec le predicesseur conserve et le manifeste qui suit.
param([switch]$SkipGates)

$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$engine = Join-Path $root 'sdk\Engine'
$perf = $PSScriptRoot
$log = Join-Path $perf 'r83.out.log'
# Piges de la marche r83 (1er decembre, 11:10) : quand je redirectais la sortie
# de cargo dans le MEME fichier que mes marqueurs, PowerShell gardait le flux
# ouvert et mes Add-Content echouaient ("Le flux ne peut pas etre lu",
# GetContentWriterArgumentError). Mes marqueurs de fin disparaissaient, et avec
# eux la preuve que les portes 4 a 6 avaient tourne. Desormais deux fichiers :
# les marqueurs ici, la sortie des etapes la.
$steps = Join-Path $perf 'r83-steps.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$env:RUSTUP_TOOLCHAIN = '1.98.1'
$env:PYTHONIOENCODING = 'utf-8'
Set-Content -LiteralPath $log -Value "=== r83 commence $stamp"
Set-Content -LiteralPath $steps -Value "=== r83 sortie des etapes $stamp"

function Step($name, $body) {
    Add-Content -LiteralPath $log -Value "=== $name start $(Get-Date -Format o)"
    Add-Content -LiteralPath $steps -Value "=== $name start $(Get-Date -Format o)"
    try {
        & $body *>> $steps
    } catch {
        Add-Content -LiteralPath $steps -Value "$name : exception ($($_.Exception.Message.Split([char]10)[0]))"
    }
    Add-Content -LiteralPath $log -Value "=== $name exit $LASTEXITCODE end $(Get-Date -Format o)"
    Add-Content -LiteralPath $steps -Value "=== $name exit $LASTEXITCODE end $(Get-Date -Format o)"
    if ($LASTEXITCODE -ne 0) { $script:fails += $name }
}

$fails = @()
if ($SkipGates) {
    Add-Content -LiteralPath $log -Value "PORTES SAUTEES sur demande"
} else {
    Set-Location $engine
    Step 'fmt' { cargo fmt --check --all }
    Step 'clippy-workspace' { cargo clippy --locked --workspace --all-targets -- -D warnings }
    Step 'clippy-workspace-diag' { cargo clippy --locked --workspace --all-targets --features diagnostics -- -D warnings }
    Step 'clippy-graphics-diag' { cargo clippy --locked -p gta6-graphics --all-targets --features diagnostics -- -D warnings }
    Step 'test-workspace' { cargo test --locked --workspace }
    Step 'test-graphics-diag' { cargo test --locked --release --features diagnostics -p gta6-graphics -- --test-threads=1 --skip 'queue2::tests::warp' }
}
if ($fails.Count -gt 0) {
    Add-Content -LiteralPath $log -Value "GATES-FAILED $($fails -join ',') - rien n'est livre"
    exit 1
}
# Deuxieme filet (marche r83) : une porte dont le marqueur de fin n'est pas dans
# mon journal n'est pas une porte jouee. Je compte les six, je les exige.
$marqueurs = @(Get-Content -LiteralPath $log -Encoding UTF8 |
    Where-Object { $_ -match '^=== (fmt|clippy-workspace|clippy-workspace-diag|clippy-graphics-diag|test-workspace|test-graphics-diag) exit 0 end' })
if ($marqueurs.Count -ne 6) {
    Add-Content -LiteralPath $log -Value "MARQUEURS-INSUFFISANTS $($marqueurs.Count)/6 - rien n'est livre"
    exit 1
}
Add-Content -LiteralPath $log -Value "portes vertes et marquees : 6/6"

Step 'build-release' {
    # Le script d'emballage se joue dans son propre procede : dans le mien, son
    # ErrorActionPreference = Stop transforme chaque ligne stderr de cargo en
    # erreur terminante et tue la chaine (constate 1er decembre a 10:34, apres
    # des portes vertes). Separe, il se comporte comme ma construction de
    # diagnostic.
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'sdk\Tools\Build\build-for-install.ps1') -Configuration release
}
if ($fails.Count -gt 0) { Add-Content -LiteralPath $log -Value 'BUILD-FAILED - rien n est livre'; exit 1 }

$packaged = Join-Path $root 'sdk\Build\package\release\GTA6.exe'
$manifest = Join-Path $root 'sdk\Build\package\release\build-info.json'
$played = Join-Path $root 'GTA6.exe'
$playedManifest = Join-Path $root 'build-info.json'
if (-not (Test-Path -LiteralPath $packaged)) { Add-Content -LiteralPath $log -Value 'NO-PACKAGED-EXE'; exit 1 }
if ((Get-Item -LiteralPath $packaged).Length -lt 1MB) { Add-Content -LiteralPath $log -Value 'PACKAGED-TOO-SMALL'; exit 1 }

$before = (Get-FileHash -LiteralPath $played -Algorithm SHA256).Hash.ToLower()
$keep = Join-Path $root "sdk\Build\GTA6-livre-$stamp-$($before.Substring(0,16)).exe"
Copy-Item -LiteralPath $played -Destination $keep -Force
Copy-Item -LiteralPath $packaged -Destination $played -Force
if (Test-Path -LiteralPath $manifest) { Copy-Item -LiteralPath $manifest -Destination $playedManifest -Force }
$after = (Get-FileHash -LiteralPath $played -Algorithm SHA256).Hash.ToLower()
Add-Content -LiteralPath $log -Value ("livre {0} {1} octets (predicesseur {2} conserve {3} octets)" -f `
    $after.Substring(0,16), (Get-Item -LiteralPath $played).Length, $before.Substring(0,16), (Get-Item -LiteralPath $keep).Length)
if ($after -ne (Get-FileHash -LiteralPath $packaged -Algorithm SHA256).Hash.ToLower()) {
    Add-Content -LiteralPath $log -Value 'COPY-MISMATCH - la racine ne porte pas le binaire emballe'
    exit 1
}

if (@(Get-Process | Where-Object { $_.ProcessName -like 'pret-r83*' -or $_.ProcessName -eq 'GTA6' }).Count -gt 0) {
    Add-Content -LiteralPath $log -Value 'ARRETE : une course tourne deja'
    exit 1
}
