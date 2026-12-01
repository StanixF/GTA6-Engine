# R86 : quel est le prix reel de ma sonde, et ce prix tombe-t-il sur mon image ?
#
# Deux choses a rendre, avec UN SEUL binaire (celu de la racine, f7d02d95...) :
#
# 1. LE PRIX. La marche r84 avait rendu " +13,6 % d'image avec GTA6_XMEM_METER=1 "
#    en la comparant a la course r81c-sans. Erreurs relevees en relisant les
#    summaries : les deux courses ne jouaient pas le meme binaire (r81c :
#    6ec71441..., le livre de r81 ; r84 : 8f0b20bd..., le livre de r83). Le
#    confondant est borne (mon regroupement vaut +0,1 % d'image, p ~ 0,88,
#    mesure a la marche r82), mais ce n'etait pas une paire. Ici les deux bras
#    jouent la MEME copie, verifiee a l'empreinte, et ne different que par la
#    variable.
#
# 2. LA TRANSMISSION. Ma marche r85 vient de rendre, sur le binaire livre : mes
#    lecteurs du verrou de remappage ne bloquent JAMAIS (0 ms attendus, 0 de 0
#    lectures) mais sont RENVOYES ~1 259 fois par image longue. Donc le temps de
#    remappage n'est pas une attente : c'est le travail du fil qui l'appelle.
#    Reste a savoir si ce fil-la borne l'image. Plutot que d'ecrire un nouveau
#    commutateur, je me sers du prix de la sonde comme d'une experience : elle
#    AJOUTE du travail dans mes fenetres de remappage (parcours page par page).
#    Si mon image monte du meme ordre que le remappage ajoute, le travail du fil
#    de remappage est sur le chemin critique et ma piste de l'attaquer vaut la
#    peine. Si mon image ne bouge pas, c'est la lecon de r83 une deuxieme fois.
#
# Ordre : sans, avec, sans, avec. Deux paires, parce qu'une paire ne rendait que
# 18 cases appariees par dessins. Une seule course active a la fois : j'attends
# la mort du procede GTA6 entre les bras (la marche r85 a montre que le titre
# s'arrete de lui-meme vers 245 s - ses rapports breakpad sont dans le journal).
param([int]$Seconds = 300, [int]$Pairs = 2)

$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$log = Join-Path $perf 'r86.out.log'
$steps = Join-Path $perf 'r86-steps.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$env:PYTHONIOENCODING = 'utf-8'
Set-Content -LiteralPath $log -Value "=== r86 commence $stamp"
Set-Content -LiteralPath $steps -Value "=== r86 sortie des etapes $stamp"

$played = Join-Path $root 'GTA6.exe'
if (-not (Test-Path -LiteralPath $played)) { Add-Content -LiteralPath $log -Value 'PAS DE BINAIRE A LA RACINE'; exit 1 }
$sha = (Get-FileHash -LiteralPath $played -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
$bytes = (Get-Item -LiteralPath $played).Length
Add-Content -LiteralPath $log -Value ("binaire des deux bras : {0} ({1} octets)" -f $sha, $bytes)
if ($bytes -lt 1MB) { Add-Content -LiteralPath $log -Value 'BINAIRE TROP PETIT'; exit 1 }

# Le meme fichier sert aux deux bras : je le copie une fois, a l'empreinte verifiee,
# et chaque bras joue cette copie. Un bras ne peut plus jouer un autre exe que l'autre.
$shared = Join-Path $perf ("bin-r86-livre-{0}.exe" -f $stamp)
Copy-Item -LiteralPath $played -Destination $shared -Force
if ((Get-FileHash -LiteralPath $shared -Algorithm SHA256).Hash.Substring(0, 16).ToLower() -ne $sha) {
    Add-Content -LiteralPath $log -Value 'ARRETE : la copie partagee differe de la racine'; exit 1
}
$needle = [byte[]](71,84,65,54,95,88,77,69,77,95,77,69,84,69,82)  # GTA6_XMEM_METER
$raw = [System.IO.File]::ReadAllBytes($shared)
$found = 0
for ($i = 0; $i -lt $raw.Length - $needle.Length; $i++) {
    $ok = $true
    for ($j = 0; $j -lt $needle.Length; $j++) { if ($raw[$i + $j] -ne $needle[$j]) { $ok = $false; break } }
    if ($ok) { $found++ }
}
Add-Content -LiteralPath $log -Value ("commutateur de sonde dans le binaire des deux bras : {0} fois" -f $found)
if ($found -lt 1) { Add-Content -LiteralPath $log -Value 'ARRETE : la sonde est absente du binaire'; exit 1 }
if (@(Get-Process | Where-Object { $_.ProcessName -like 'bin-r86*' -or $_.ProcessName -eq 'GTA6' }).Count -gt 0) {
    Add-Content -LiteralPath $log -Value 'ARRETE : une course tourne deja'; exit 1
}

$presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })

function Bras($nom, $variables, $shared, $presses, $Seconds, $log, $steps) {
    $sub = Get-Date -Format 'yyyyMMdd-HHmmss'
    $label = "sonde-paire-r86-$nom"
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
    $dossier = @(Get-ChildItem -LiteralPath $perf -Directory | Where-Object { $_.Name -like "*$label*" } | Sort-Object Name | Select-Object -Last 1)
    if ($dossier.Count -gt 0) { Add-Content -LiteralPath $log -Value ("dossier $nom : {0}" -f $dossier[0].Name) }
    # Une seule course active a la fois : j'attends que le procede soit parti.
    for ($n = 0; $n -lt 30; $n++) {
        if (@(Get-Process | Where-Object { $_.ProcessName -eq 'GTA6' -or $_.ProcessName -like 'bin-r86*' }).Count -eq 0) { break }
        Start-Sleep -Seconds 2
    }
    Add-Content -LiteralPath $log -Value "run-done $nom $(Get-Date -Format o)"
}

for ($p = 1; $p -le $Pairs; $p++) {
    Bras "sans-$p" @('GTA6_KEYS_STOP_AT_ENTRY=1') $shared $presses $Seconds $log $steps
    Bras "avec-$p" @('GTA6_KEYS_STOP_AT_ENTRY=1', 'GTA6_XMEM_METER=1') $shared $presses $Seconds $log $steps
}
Add-Content -LiteralPath $log -Value "R86-TERMINEE $(Get-Date -Format o)"
