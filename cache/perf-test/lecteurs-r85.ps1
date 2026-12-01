# R85 (course) : une seule course de 300 s sur le binaire livre, AUCUNE variable
# de sonde, pour lire mes quatre nouveaux compteurs de LECTEURS du verrou de
# remappage dans mes lignes « long frame ».
#
# Je ne pose pas GTA6_XMEM_METER : la marche r84 a mesure son prix — +13,6 % sur
# la mediane de l'image (493,1 contre 433,8 ms) et +19 % sur mes images longues
# (935,5 contre 786,5 ms), parce que la sonde parcourt page par page ce qu'elle
# veut connaitre. Sa decomposition reste instructive (92,4 % du temps dans les
# appels d'hote, 53,3 % a reprendre les vues, 35,0 % a les poser, 41,3 % des
# appels et 50,3 % du temps venus de MA propre copie de pages, et zero
# redondance : 0 appel sur 438 464 trouvait une vue a l'adresse), mais ses
# valeurs absolues sont gonflees. Cette marche-ci doit rendre du non gonfle.
param([int]$Seconds = 300)

$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$log = Join-Path $perf 'r85-course.out.log'
$steps = Join-Path $perf 'r85-course-steps.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$env:PYTHONIOENCODING = 'utf-8'
Set-Content -LiteralPath $log -Value "=== r85 course commencee $stamp"
Set-Content -LiteralPath $steps -Value "=== r85 course sortie $stamp"

$played = Join-Path $root 'GTA6.exe'
if (-not (Test-Path -LiteralPath $played)) { Add-Content -LiteralPath $log -Value 'PAS DE BINAIRE A LA RACINE'; exit 1 }
$sha = (Get-FileHash -LiteralPath $played -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
Add-Content -LiteralPath $log -Value ("livre joue : {0} ({1} octets)" -f $sha, (Get-Item -LiteralPath $played).Length)

# Le binaire de la racine est-il bien celui que ship-r85 a livre ? Je lis son
# marqueur de fin plutot que de supposer.
$livre = @(Get-Content -LiteralPath (Join-Path $perf 'r85.out.log') -Encoding UTF8 |
    Where-Object { $_ -match ('livre {0}' -f $sha) })
if ($livre.Count -lt 1) { Add-Content -LiteralPath $log -Value 'ARRETE : la racine ne porte pas le binaire que ship-r85 a livre'; exit 1 }

$needle = [byte[]](114,101,97,100,101,114,115,32,119,97,105,116,101,100)  # readers waited
$raw = [System.IO.File]::ReadAllBytes($played)
$found = 0
for ($i = 0; $i -lt $raw.Length - $needle.Length; $i++) {
    $ok = $true
    for ($j = 0; $j -lt $needle.Length; $j++) { if ($raw[$i + $j] -ne $needle[$j]) { $ok = $false; break } }
    if ($ok) { $found++ }
}
Add-Content -LiteralPath $log -Value ("clause de lecture dans le binaire : {0} fois" -f $found)
if ($found -lt 1) { Add-Content -LiteralPath $log -Value 'ARRETE : ma clause n est pas dans le binaire joue'; exit 1 }

if (@(Get-Process | Where-Object { $_.ProcessName -like 'bin-r85*' -or $_.ProcessName -eq 'GTA6' }).Count -gt 0) {
    Add-Content -LiteralPath $log -Value 'ARRETE : une course tourne deja'
    exit 1
}

$fresh = Join-Path $perf ("bin-r85-livre-{0}.exe" -f $stamp)
Copy-Item -LiteralPath $played -Destination $fresh -Force
if ((Get-FileHash -LiteralPath $fresh -Algorithm SHA256).Hash.Substring(0, 16).ToLower() -ne $sha) {
    Add-Content -LiteralPath $log -Value 'ARRETE : copie differente du binaire de la racine'; exit 1
}

$label = "lecteurs-du-verrou-r85"
$sub = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $perf ("cache-{0}-{1}" -f $label, $sub)
Copy-Item -LiteralPath (Join-Path $perf 'cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $perf ("saves-{0}-{1}" -f $label, $sub)
Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
$presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })

Add-Content -LiteralPath $log -Value ("course : {0} s, aucune sonde, reglages livres ({1})" -f $Seconds, $sha)
# Enveloppe essayee : la marche r84 a appris que mon harnais TERMINAIT ma chaine.
# Ses gates finales sont des `throw` (captures exactes manquantes, entree de jeu
# non vue), et un throw traverse l'appel `&` : mes marqueurs d'apres-course
# n'ont jamais ete ecrits, alors que la course, elle, avait rendu 300 s de jeu.
# Donc j'appelle, je note la plainte, et je rends mes marqueurs quand meme.
try {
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
        -Variables @('GTA6_KEYS_STOP_AT_ENTRY=1') *>> $steps
    $code = $LASTEXITCODE
} catch {
    $code = 'lendemain-d-un-throw'
    Add-Content -LiteralPath $steps -Value ("LARME du harnais : {0}" -f $_.Exception.Message.Split([char]10)[0])
    Add-Content -LiteralPath $log -Value ("harnais interrompu par sa propre porte : {0}" -f $_.Exception.Message.Split([char]10)[0])
}
Add-Content -LiteralPath $log -Value ("=== course rendue {0} end {1}" -f $code, (Get-Date -Format o))
$dossier = @(Get-ChildItem -LiteralPath $perf -Directory | Where-Object { $_.Name -like "*$label*" } | Sort-Object Name | Select-Object -Last 1)
if ($dossier.Count -gt 0) { Add-Content -LiteralPath $log -Value ("dossier : {0}" -f $dossier[0].Name) }
Add-Content -LiteralPath $log -Value "R85-COURSE-TERMINEE"
