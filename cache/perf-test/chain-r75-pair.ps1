# R75 : paire `GTA6_COPY_CHUNK` avec deux corrections de ma part.
#
# 1) Le 1/12 a 08:50, ma porte de prefiltre rendait " lignes tenues 0 " sur un dossier qui
#    contenait 26 lignes `draws/frame` dont 4 au-dessus de 2 000 dessins et 115 lignes de copie
#    par pieces. Cause : `Newest` rend deja un chemin (string), et je passais `$pre.FullName` a
#    `Newlines` - donc `Join-Path $null 'stderr.log'` et une lecture vide. Le meme bug aurait
#    passe des arguments vides a `chunk-r75.py` et `pair-summary.py` a l'etape 2. Toute la chaine
#    est ecrite pour des chaines.
# 2) `-SkipPreflight` : quand un prefiltre vient de prouver les deux conditions sur dossier
#    existant, on ne rejoue pas 150 s pour re-gagner 150 s. La validation est la meme, jouee sur
#    le dossier nomme.
param([switch]$SkipPreflight)
$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$perf = Join-Path $root 'cache\perf-test'
$log = Join-Path $perf 'copie-par-piece-r75.out.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o) (skip-preflight=$SkipPreflight)"
$script = Join-Path $perf 'pagechunk-r75.ps1'
$reader = Join-Path $perf 'chunk-r75.py'
$env:PYTHONIOENCODING = 'utf-8'

function CountLines($path, $pattern) {
    if (-not (Test-Path -LiteralPath $path)) { return -1 }
    $text = Get-Content -LiteralPath $path -Raw -Encoding UTF8
    return ([regex]::Matches($text, $pattern)).Count
}

function Newest($filter) {
    $d = Get-ChildItem -LiteralPath $perf -Directory -Filter $filter |
        Where-Object { $_.Name -notlike 'saves-*' -and $_.Name -notlike 'cache-*' } |
        Sort-Object Name | Select-Object -Last 1
    if ($null -eq $d) { return $null }
    return $d.FullName
}

# Lignes de trame reellement " tenues " : dessins >= 2 000, comme le veulent mes regles de paire.
function Gate($dir, $who) {
    $stderr = Join-Path $dir 'stderr.log'
    $held = 0
    if (Test-Path -LiteralPath $stderr) {
        $text = Get-Content -LiteralPath $stderr -Raw -Encoding UTF8
        foreach ($m in [regex]::Matches($text, '([0-9.]+) draws/frame')) {
            if ([double]$m.Groups[1].Value -ge 2000) { $held += 1 }
        }
    }
    $chunk = CountLines $stderr 'pieces made in place, [1-9]'
    Add-Content -Path $log -Value "$who : lignes tenues $held, lignes de pieces en place $chunk ($dir)"
    if ($held -lt 3) { Add-Content -Path $log -Value "$who-REFUSE : pas de lignes en jeu"; return $false }
    if ($chunk -lt 1) {
        Add-Content -Path $log -Value "$who-REFUSE : la copie par pieces ne tourne pas - la variable na pas atteint le moteur"
        return $false
    }
    return $true
}

# 1) Prefiltre 150 s AVEC la variable. Double porte : le titre est entre en jeu ET la copie par
#    pieces tourne vraiment (copies non nulles faites en place).
$ok = $true
if ($SkipPreflight) {
    $pre = Newest '*-copie-par-piece-preflight-r75*'
    Add-Content -Path $log -Value "=== prefiltre valide sur dossier deja joue : $pre"
    if ($null -eq $pre) { Add-Content -Path $log -Value 'NO-PREFLIGHT-RUN'; exit 1 }
    $ok = Gate $pre 'preflight'
} else {
    & $script -Preflight -With
    $pre = Newest '*-copie-par-piece-preflight-r75*'
    Add-Content -Path $log -Value "=== preflight returned $(Get-Date -Format o) : $pre"
    if ($null -eq $pre) { Add-Content -Path $log -Value 'NO-PREFLIGHT-RUN'; exit 1 }
    $ok = Gate $pre 'preflight'
}
if (-not $ok) { Add-Content -Path $log -Value "ARRETE $(Get-Date -Format o)"; exit 1 }

# 2) La paire : 300 s sans, 300 s avec, meme binaire, meme graine, cache chaud neuf par course.
& $script
$sans = Newest '*-copie-par-piece-r75-sans'
& $script -With
$avec = Newest '*-copie-par-piece-r75-avec'
if ($null -eq $sans -or $null -eq $avec) { Add-Content -Path $log -Value 'COURSES-MANQUANTES'; exit 1 }
Add-Content -Path $log -Value "=== paire $(Get-Date -Format o)"
if (-not (Gate $sans 'sans')) { Add-Content -Path $log -Value "ARRETE-apres-sans $(Get-Date -Format o)"; exit 1 }
Gate $avec 'avec' | Out-Null
& python $reader $sans $avec *>> $log
& python (Join-Path $perf 'pair-summary.py') $sans $avec *>> $log

# 3) Les images : la copie par pieces ne doit rien couter a l'ecran.
foreach ($n in 1, 2, 3) {
    $a = Get-ChildItem -LiteralPath (Join-Path $sans 'exact-capture') -Filter '*.png' -EA SilentlyContinue |
        Sort-Object Name | Select-Object -Index ($n - 1)
    $b = Get-ChildItem -LiteralPath (Join-Path $avec 'exact-capture') -Filter '*.png' -EA SilentlyContinue |
        Sort-Object Name | Select-Object -Index ($n - 1)
    if ($null -eq $a -or $null -eq $b) { continue }
    Add-Content -Path $log -Value "--- capture $n"
    & python (Join-Path $perf 'diff-pair.py') $a.FullName $b.FullName *>> $log
}
foreach ($r in @($sans, $avec)) {
    Add-Content -Path $log -Value "$([System.IO.Path]::GetFileName($r)) captures: $((Get-ChildItem -LiteralPath (Join-Path $r 'exact-capture') -EA SilentlyContinue).Count)"
}
Add-Content -Path $log -Value "=== r75 done $(Get-Date -Format o)"
