# R84 : faire dire a mon binaire LIVRE ou vont mes 505 ms de remappage.
#
# Mon analyse des images longues (cache/perf-test/longues-images-livre-r81-1er-
# decembre.txt) rend ceci, sur le binaire que le fondateur joue : mes images
# longues durent 788 ms a la mediane et mon remappage de mémoire du titre en
# represente 68,4 % (mediane des ratios), pour 819 appels, soit 0,62 ms l'appel,
# avec 0,0 ms d'attente du verrou. Ce n'est donc pas de la concurrence : c'est
# le travail lui-meme. Et 61 643 fautes de page par image longue.
#
# Mon compteur de remappage existe deja dans le binaire livre (GTA6_XMEM_METER,
# verifie par lecture de l'exe) : il rend, par 64 appels, le detail du prix
# (decomposition du blanc + map + commit + reprise des vues + listing de mes
# pages + annonce au cote GPU) et, surtout, il me dit COMBIEN de mes remappages
# etaient inutiles : ceux qui trouvent a l'adresse la vue montrant deja
# exactement les pages demandees, et ceux de ma propre copie de pages
# (map_alias) qui redemandent a la destination ce qu'elle montre deja.
#
# Donc cette marche ne change aucune ligne de code : une seule course de 300 s
# sur le binaire de la racine, copie verifiee a l'empreinte, avec la seule
# variable du compteur. Je ne compare rien : j'ouvre une anatomie.
param([int]$Seconds = 300)

$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
# Regle posee par la marche r83 : deux fichiers. Mes marqueurs d'un cote, la
# sortie des etapes de l'autre, parce qu'une redirection fusionnee garde le flux
# ouvert et fait echouer mes Add-Content sur le MEME fichier.
$log = Join-Path $perf 'r84.out.log'
$steps = Join-Path $perf 'r84-steps.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$env:PYTHONIOENCODING = 'utf-8'
Set-Content -LiteralPath $log -Value "=== r84 commence $stamp"
Set-Content -LiteralPath $steps -Value "=== r84 sortie $stamp"

$played = Join-Path $root 'GTA6.exe'
if (-not (Test-Path -LiteralPath $played)) { Add-Content -LiteralPath $log -Value 'PAS DE BINAIRE A LA RACINE'; exit 1 }
$sha = (Get-FileHash -LiteralPath $played -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
$bytes = (Get-Item -LiteralPath $played).Length
Add-Content -LiteralPath $log -Value ("livre joue : {0} ({1} octets)" -f $sha, $bytes)
if ($bytes -lt 1MB) { Add-Content -LiteralPath $log -Value 'BINAIRE TROP PETIT'; exit 1 }
$needle = [byte[]](71,84,65,54,95,88,77,69,77,95,77,69,84,69,82)  # GTA6_XMEM_METER
$raw = [System.IO.File]::ReadAllBytes($played)
$found = 0
for ($i = 0; $i -lt $raw.Length - $needle.Length; $i++) {
    $ok = $true
    for ($j = 0; $j -lt $needle.Length; $j++) { if ($raw[$i + $j] -ne $needle[$j]) { $ok = $false; break } }
    if ($ok) { $found++ }
}
Add-Content -LiteralPath $log -Value ("commutateur du compteur present dans le binaire : {0} fois" -f $found)
if ($found -lt 1) { Add-Content -LiteralPath $log -Value 'ARRETE : le binaire joue ne connait pas GTA6_XMEM_METER'; exit 1 }

if (@(Get-Process | Where-Object { $_.ProcessName -like 'bin-r84*' -or $_.ProcessName -eq 'GTA6' }).Count -gt 0) {
    Add-Content -LiteralPath $log -Value 'ARRETE : une course tourne deja'
    exit 1
}

$fresh = Join-Path $perf ("bin-r84-livre-{0}.exe" -f $stamp)
Copy-Item -LiteralPath $played -Destination $fresh -Force
$now = (Get-FileHash -LiteralPath $fresh -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
if ($now -ne $sha) { Add-Content -LiteralPath $log -Value ("ARRETE : la copie n'est pas le binaire de la racine ({0})" -f $now); exit 1 }

$label = "compteur-remappage-r84"
$sub = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $perf ("cache-{0}-{1}" -f $label, $sub)
Copy-Item -LiteralPath (Join-Path $perf 'cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $perf ("saves-{0}-{1}" -f $label, $sub)
Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
$presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })

Add-Content -LiteralPath $log -Value ("course : {0} s, compteur seul, aucune autre variable ({1})" -f $Seconds, $now)
& (Join-Path $perf 'run-direct-diag.ps1') `
    -Seconds $Seconds `
    -Label $label `
    -SceneId "$label-$sub" `
    -Engine $fresh `
    -DataDir $data `
    -CacheMode 'warm' `
    -CacheDir $cache `
    -RequireGameplayAfter ([Math]::Min(120, $Seconds - 30)) `
    -MinimumDraws 2000 `
    -KeysFrames ($presses -join ',') `
    -CaptureAt @(60, 160, 260) `
    -Variables @('GTA6_KEYS_STOP_AT_ENTRY=1', 'GTA6_XMEM_METER=1') *>> $steps
$code = $LASTEXITCODE
Add-Content -LiteralPath $log -Value ("=== course rendue {0} end {1}" -f $code, (Get-Date -Format o))
$dossier = @(Get-ChildItem -LiteralPath $perf -Directory | Where-Object { $_.Name -like "*$label*" } | Sort-Object Name | Select-Object -Last 1)
if ($dossier.Count -gt 0) { Add-Content -LiteralPath $log -Value ("dossier : {0}" -f $dossier[0].Name) }
Add-Content -LiteralPath $log -Value "R84-COURSE-TERMINEE"
