# R85 : livrer mes quatre compteurs de LECTEURS du verrou de remappage.
#
# Ce que mes courses disent deja, sur le binaire livre et SANS sonde (quatre
# dossiers r81, 545 lignes « long frame ») : mes images longues font 438,6 s et
# mon remappage de mémoire du titre en occupe 269,4 s, soit 61,4 %. L'attente
# des ecrivains dans ce verrou : 189 ms, soit 0,07 %. Donc les remappages ne se
# mettent pas les uns derriere les autres — mais cela ne dit toujours pas si
# MON IMAGE les attend. Un verrou d'ecriture exclusif peut etre occupe pendant
# que les fils qui font l'image sont bouches ailleurs. Le maillon qui me reste
# a voir est de mon cote : combien de temps un LECTEUR de mémoire du titre
# attend qu'un remappage lache (draw.rs, les sommets lus a la soumission ;
# texture.rs, la relecture), et combien de fois try_read l'a renvoyé parce
# qu'un remappage tenait (texture.rs no_wait : ce lecteur-la prend alors un
# chemin plus lent, et ce n'est pas compte).
#
# La marche ajoute donc quatre compteurs et une clause dans ma ligne framelog,
# sans changer ce que le moteur fait. Rien d'autre.
#
# Chaine, dans l'ordre : six portes (saveur release ET saveur diagnostics) ->
# build-for-install release -> copie a la racine, predicesseur conserve,
# manifeste qui suit. Deux fichiers de journal (regle posee par r83 : une
# redirection fusionnee qui tient le meme flux fait echouer mes Add-Content).
param([switch]$SkipGates)

$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$engine = Join-Path $root 'sdk\Engine'
$perf = $PSScriptRoot
$log = Join-Path $perf 'r85.out.log'
$steps = Join-Path $perf 'r85-steps.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$env:RUSTUP_TOOLCHAIN = '1.98.1'
$env:PYTHONIOENCODING = 'utf-8'
Set-Content -LiteralPath $log -Value "=== r85 commence $stamp"
Set-Content -LiteralPath $steps -Value "=== r85 sortie des etapes $stamp"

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
$marqueurs = @(Get-Content -LiteralPath $log -Encoding UTF8 |
    Where-Object { $_ -match '^=== (fmt|clippy-workspace|clippy-workspace-diag|clippy-graphics-diag|test-workspace|test-graphics-diag) exit 0 end' })
if ($marqueurs.Count -ne 6) {
    Add-Content -LiteralPath $log -Value "MARQUEURS-INSUFFISANTS $($marqueurs.Count)/6 - rien n'est livre"
    exit 1
}
Add-Content -LiteralPath $log -Value "portes vertes et marquees : 6/6"

Step 'build-release' {
    # Son propre procede : le script d'emballage se joue avec
    # ErrorActionPreference = Stop, et chaque ligne stderr de cargo devient alors
    # une erreur terminante dans mon procede a moi (constate 1er decembre).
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
# Le binaire livre porte-t-il ma nouvelle clause ? Je la cherche dans les
# octets avant de dire qu'elle est mesuree.
$needle = [byte[]](114,101,97,100,101,114,115,32,119,97,105,116,101,100)  # readers waited
$raw = [System.IO.File]::ReadAllBytes($played)
$found = 0
for ($i = 0; $i -lt $raw.Length - $needle.Length; $i++) {
    $ok = $true
    for ($j = 0; $j -lt $needle.Length; $j++) { if ($raw[$i + $j] -ne $needle[$j]) { $ok = $false; break } }
    if ($ok) { $found++ }
}
Add-Content -LiteralPath $log -Value ("ma clause de lecture dans le binaire livre : {0} fois" -f $found)
if ($found -lt 1) { Add-Content -LiteralPath $log -Value 'ARRETE : clause absente du binaire livre'; exit 1 }
Add-Content -LiteralPath $log -Value "R85-LIVRE"
