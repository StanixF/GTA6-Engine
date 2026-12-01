# R76 : paire `GTA6_CARD_JOIN_FETCH` sans, puis avec, sur le meme binaire que r75.
#
# Porte d'activation : le regroupage de fetch n'a pas de ligne de compteur a lui. La preuve que la
# variable a atteint le moteur se lit donc dans `environment` du summary.json de la course avec, et
# seulement la. Les trois captures comparent l'ecran, et `pair-summary.py` rend `submissions` et
# les compteurs de la ligne budget (carte, retour) — ce que le regroupage est cense bouger.
$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$perf = Join-Path $root 'cache\perf-test'
$log = Join-Path $perf 'regroupement-fetch-r76.out.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$script = Join-Path $perf 'pagejoin-r76.ps1'
$env:PYTHONIOENCODING = 'utf-8'

function Newest($filter) {
    $d = Get-ChildItem -LiteralPath $perf -Directory -Filter $filter |
        Where-Object { $_.Name -notlike 'saves-*' -and $_.Name -notlike 'cache-*' } |
        Sort-Object Name | Select-Object -Last 1
    if ($null -eq $d) { return $null }
    return $d.FullName
}

function Gate($dir, $who, $needVar) {
    $summary = Join-Path $dir 'summary.json'
    $stderr = Join-Path $dir 'stderr.log'
    if (-not (Test-Path -LiteralPath $summary)) { Add-Content -Path $log -Value "$who : pas de summary.json"; return $false }
    $sm = Get-Content -LiteralPath $summary -Raw -Encoding UTF8 | ConvertFrom-Json
    $held = 0
    $text = Get-Content -LiteralPath $stderr -Raw -Encoding UTF8
    foreach ($m in [regex]::Matches($text, '([0-9.]+) draws/frame')) {
        if ([double]$m.Groups[1].Value -ge 2000) { $held += 1 }
    }
    $have = $sm.environment.PSObject.Properties.Name -contains 'GTA6_CARD_JOIN_FETCH'
    Add-Content -Path $log -Value "$who : lignes tenues $held, engine $($sm.engineSha256.Substring(0,16)) $($sm.engineBytes) octets, variable dans environment=$have"
    if ($held -lt 3) { Add-Content -Path $log -Value "$who-REFUSE : pas assez de lignes en jeu"; return $false }
    if ($needVar -and -not $have) { Add-Content -Path $log -Value "$who-REFUSE : la variable n'a pas atteint le moteur"; return $false }
    if (-not $needVar -and $have) { Add-Content -Path $log -Value "$who-REFUSE : le temoin porte la variable"; return $false }
    return $true
}

& $script
$sans = Newest '*-regroupement-fetch-r76-sans'
if ($null -eq $sans) { Add-Content -Path $log -Value 'COURSE-SANS-MANQUANTE'; exit 1 }
if (-not (Gate $sans 'sans' $false)) { Add-Content -Path $log -Value "ARRETE $(Get-Date -Format o)"; exit 1 }

& $script -With
$avec = Newest '*-regroupement-fetch-r76-avec'
if ($null -eq $avec) { Add-Content -Path $log -Value 'COURSE-AVEC-MANQUANTE'; exit 1 }
if (-not (Gate $avec 'avec' $true)) { Add-Content -Path $log -Value "ARRETE $(Get-Date -Format o)"; exit 1 }

Add-Content -Path $log -Value "=== paire $(Get-Date -Format o)"
& python (Join-Path $perf 'pair-summary.py') $sans $avec *>> $log
foreach ($n in 1, 2, 3) {
    $a = Get-ChildItem -LiteralPath (Join-Path $sans 'exact-capture') -Filter '*.png' -EA SilentlyContinue |
        Sort-Object Name | Select-Object -Index ($n - 1)
    $b = Get-ChildItem -LiteralPath (Join-Path $avec 'exact-capture') -Filter '*.png' -EA SilentlyContinue |
        Sort-Object Name | Select-Object -Index ($n - 1)
    if ($null -eq $a -or $null -eq $b) { continue }
    Add-Content -Path $log -Value "--- capture $n"
    & python (Join-Path $perf 'diff-pair.py') $a.FullName $b.FullName *>> $log
}
Add-Content -Path $log -Value "=== r76 done $(Get-Date -Format o)"
