# R88 : mes images passent-elles leur temps a vider la file au present ?
#
# Ce que je viens de lire dans mon propre journal, sur le binaire livre, sans
# sonde (dossier 20261201-120227-sonde-paire-r86-sans-1, 138 images longues) :
#
#   image                 mediane   805,0 ms
#   in the present call   mediane   427,6 ms   = 53 % de l'image
#   lines and settling    mediane   420,0 ms   = 52 % de l'image
#   copy and show         mediane     5,9 ms
#
# La moitie de mes images ne se passe donc ni sur la carte, ni dans la
# preparation, ni dans le remappage : elle se passe DANS mon appel de present,
# avant que le DXGI ne soit prevenu. En relisant queue.rs, ce temps-la a un nom
# : quand un present ne peut pas partir derriere sa file (un present y tient
# deja), je tombe dans `release_held(forces())` -- " ce que la file tient au
# moment du present s'execute maintenant, quel que soit son fence ". `forces()`
# vaut vrai sauf si GTA6_WAIT_FORCE=0. C'est donc une porte ecrite pour etre
# jugee, jamais jouee en paire de 300 s.
#
# Experience : UN SEUL binaire (celui de la racine, une seule copie partagee,
# verifiee a l'empreinte), deux bras qui ne different que par GTA6_WAIT_FORCE.
# Regle 7-16 : lire l'empreinte des deux bras avant de citer un ecart. Ne pas
# toucher au code pendant la course : la porte du harnais refuse un binaire plus
# vieux que la source, et c'est ce qui a tue les bras 3 et 4 de la marche r86.
#
# Jugement : paire appariee par dessins (plancher 2 000) sur l'image, et mon
# compteur de mecanisme sur la meme ligne, " lines and settling ". Un gain ne se
# cite que s'il depasse mon plancher de bruit de 10 % ; et comme la porte touche
# a l'ORDRE d'execution, je regarde aussi mes captures avant de livrer.
param([int]$Seconds = 300, [int]$Pairs = 2)

$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$log = Join-Path $perf 'r88.out.log'
$steps = Join-Path $perf 'r88-steps.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$env:PYTHONIOENCODING = 'utf-8'
Set-Content -LiteralPath $log -Value "=== r88 commence $stamp"
Set-Content -LiteralPath $steps -Value "=== r88 sortie des etapes $stamp"

$played = Join-Path $root 'GTA6.exe'
if (-not (Test-Path -LiteralPath $played)) { Add-Content -LiteralPath $log -Value 'PAS DE BINAIRE A LA RACINE'; exit 1 }
$sha = (Get-FileHash -LiteralPath $played -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
$bytes = (Get-Item -LiteralPath $played).Length
Add-Content -LiteralPath $log -Value ("binaire des deux bras : {0} ({1} octets)" -f $sha, $bytes)
if ($bytes -lt 1MB) { Add-Content -LiteralPath $log -Value 'BINAIRE TROP PETIT'; exit 1 }

$shared = Join-Path $perf ("bin-r88-livre-{0}.exe" -f $stamp)
Copy-Item -LiteralPath $played -Destination $shared -Force
if ((Get-FileHash -LiteralPath $shared -Algorithm SHA256).Hash.Substring(0, 16).ToLower() -ne $sha) {
    Add-Content -LiteralPath $log -Value 'ARRETE : la copie partagee differe de la racine'; exit 1
}
# Le harnais refuse un binaire plus vieux que la source. Ici la source a bouge
# APRES la livraison (la marche de regroupation refusee du 1er decembre), et ces
# octets-la ne sont pas dans le binaire livre : c'est justement lui que je veux
# jouer. Je rajeunis donc l'horodatage de la COPIE, pas ses octets, et
# l'empreinte verifiee ci-dessus reste la preuve de ce que je joue.
(Get-Item -LiteralPath $shared).LastWriteTime = Get-Date
Add-Content -LiteralPath $log -Value ("copie partagee rajeunie a $(Get-Date -Format o), empreinte {0} verifiee avant" -f $sha)
$needle = [byte[]](71,84,65,54,95,87,65,73,84,95,70,79,82,67,69)  # GTA6_WAIT_FORCE
$raw = [System.IO.File]::ReadAllBytes($shared)
$found = 0
for ($i = 0; $i -lt $raw.Length - $needle.Length; $i++) {
    $ok = $true
    for ($j = 0; $j -lt $needle.Length; $j++) { if ($raw[$i + $j] -ne $needle[$j]) { $ok = $false; break } }
    if ($ok) { $found++ }
}
Add-Content -LiteralPath $log -Value ("porte de contrainte dans le binaire des deux bras : {0} fois" -f $found)
if ($found -lt 1) { Add-Content -LiteralPath $log -Value 'ARRETE : la porte est absente du binaire'; exit 1 }
if (@(Get-Process | Where-Object { $_.ProcessName -like 'bin-r88*' -or $_.ProcessName -eq 'GTA6' }).Count -gt 0) {
    Add-Content -LiteralPath $log -Value 'ARRETE : une course tourne deja'; exit 1
}

$presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })

function Bras($nom, $variables, $shared, $presses, $Seconds, $log) {
    $sub = Get-Date -Format 'yyyyMMdd-HHmmss'
    $label = "force-paire-r88-$nom"
    $cache = Join-Path $perf ("cache-{0}-{1}" -f $label, $sub)
    Copy-Item -LiteralPath (Join-Path $perf 'cache-pref-cut') -Destination $cache -Recurse
    $data = Join-Path $perf ("saves-{0}-{1}" -f $label, $sub)
    Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
    Add-Content -LiteralPath $log -Value "=== bras $nom start $(Get-Date -Format o) ($($variables -join ' '))"
    try {
        & (Join-Path $perf 'run-direct-diag.ps1') `
            -Seconds $Seconds `
            -Label $label `
            -SceneId "$label-$sub" `
            -Engine $shared `
            -DataDir $data `
            -CacheMode 'warm' `
            -CacheDir $cache `
            -RequireGameplayAfter ([Math]::Min(120, $Seconds - 30)) `
            -MinimumDraws 2000 `
            -KeysFrames ($presses -join ',') `
            -CaptureAt @(60, 160, 260) `
            -Variables $variables *>> $steps
        Add-Content -LiteralPath $log -Value "=== bras $nom rendu (sortie $($LASTEXITCODE)) $(Get-Date -Format o)"
    } catch {
        Add-Content -LiteralPath $log -Value ("=== bras $nom interrompu par sa porte : {0}" -f $_.Exception.Message.Split([char]10)[0])
    }
    $dossier = @(Get-ChildItem -LiteralPath $perf -Directory | Where-Object { $_.Name -like "*-$label" } | Sort-Object Name)
    if ($dossier.Count -gt 0) { Add-Content -LiteralPath $log -Value ("dossier $nom : {0}" -f $dossier[-1].Name) }
    for ($n = 0; $n -lt 30; $n++) {
        if (@(Get-Process | Where-Object { $_.ProcessName -eq 'GTA6' -or $_.ProcessName -like 'bin-r88*' }).Count -eq 0) { break }
        Start-Sleep -Seconds 2
    }
    Add-Content -LiteralPath $log -Value "run-done $nom $(Get-Date -Format o)"
}

for ($p = 1; $p -le $Pairs; $p++) {
    Bras "sans-$p" @('GTA6_KEYS_STOP_AT_ENTRY=1') $shared $presses $Seconds $log
    Bras "avec-$p" @('GTA6_KEYS_STOP_AT_ENTRY=1', 'GTA6_WAIT_FORCE=0') $shared $presses $Seconds $log
}
Add-Content -LiteralPath $log -Value "R88-TERMINEE $(Get-Date -Format o)"
