$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$perf = Join-Path $root 'cache\perf-test'
$log = Join-Path $perf 'copie-par-piece-r75.out.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$script = Join-Path $perf 'pagechunk-r75.ps1'
$reader = Join-Path $perf 'chunk-r75.py'
$env:PYTHONIOENCODING = 'utf-8'

function Newlines($dir, $pattern) {
    $text = Get-Content -LiteralPath (Join-Path $dir 'stderr.log') -Raw -Encoding UTF8
    return ([regex]::Matches($text, $pattern)).Count
}

function Newest($filter) {
    $d = Get-ChildItem -LiteralPath $perf -Directory -Filter $filter |
        Where-Object { $_.Name -notlike 'saves-*' -and $_.Name -notlike 'cache-*' } |
        Sort-Object Name | Select-Object -Last 1
    if ($null -eq $d) { return $null }
    return $d.FullName
}

# 1) Prefiltre 150 s AVEC la variable. Double porte : le titre est entre en jeu (lignes
#    draws/frame) ET la copie par pieces tourne vraiment (ligne `GTA6_COPY_CHUNK=1` avec des
#    copies non nulles). Sans la seconde, la paire jugerait un commutateur mort.
& $script -Preflight -With
$pre = Newest '*-copie-par-piece-preflight-r75*'
Add-Content -Path $log -Value "=== preflight returned $(Get-Date -Format o) : $pre"
if ($null -eq $pre) { Add-Content -Path $log -Value 'NO-PREFLIGHT-RUN'; exit 1 }
$held = Newlines $pre.FullName 'draws/frame'
$chunk = Newlines $pre.FullName 'GTA6_COPY_CHUNK=1\): [1-9]'
Add-Content -Path $log -Value "preflight : lignes tenues $held, lignes de copie par pieces $chunk"
if ($held -lt 3) { Add-Content -Path $log -Value 'PREFLIGHT-REFUSED : pas de lignes en jeu'; exit 1 }
if ($chunk -lt 1) {
    Add-Content -Path $log -Value 'PREFLIGHT-REFUSE : la copie par pieces ne tourne pas — la variable na pas atteint le moteur'
    exit 1
}

# 2) La paire : 300 s sans, 300 s avec, meme binaire, meme graine, cache chaud neuf par course.
& $script
$sans = Newest '*-copie-par-piece-r75-sans'
& $script -With
$avec = Newest '*-copie-par-piece-r75-avec'
if ($null -eq $sans -or $null -eq $avec) { Add-Content -Path $log -Value 'COURSES-MANQUANTES'; exit 1 }
Add-Content -Path $log -Value "=== paire $(Get-Date -Format o)"
& python $reader $sans.FullName $avec.FullName *>> $log
& python (Join-Path $perf 'pair-summary.py') $sans.FullName $avec.FullName *>> $log

# 3) Les images : la copie par pieces ne doit rien couter a l'ecran.
foreach ($n in 1, 2, 3) {
    $a = Get-ChildItem -LiteralPath (Join-Path $sans.FullName 'exact-capture') -Filter '*.png' -EA SilentlyContinue |
        Sort-Object Name | Select-Object -Index ($n - 1)
    $b = Get-ChildItem -LiteralPath (Join-Path $avec.FullName 'exact-capture') -Filter '*.png' -EA SilentlyContinue |
        Sort-Object Name | Select-Object -Index ($n - 1)
    if ($null -eq $a -or $null -eq $b) { continue }
    Add-Content -Path $log -Value "--- capture $n"
    & python (Join-Path $perf 'diff-pair.py') $a.FullName $b.FullName *>> $log
}
foreach ($r in @($sans, $avec)) {
    Add-Content -Path $log -Value "$($r.Name) captures: $((Get-ChildItem -LiteralPath (Join-Path $r.FullName 'exact-capture') -EA SilentlyContinue).Count)"
}
Add-Content -Path $log -Value "=== r75 done $(Get-Date -Format o)"
