$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$perf = Join-Path $root 'cache\perf-test'
$log = Join-Path $perf 'hachage-par-unite-r71.out.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$script = Join-Path $perf 'pagehash-r71.ps1'

function Newlines($dir, $pattern) {
    # Pas besoin de retirer l'ANSI : les codes entourent le niveau et le module, le corps
    # du message reste d'un seul tenant (et PowerShell 5.1 ne connait pas `e).
    $text = Get-Content -LiteralPath (Join-Path $dir 'stderr.log') -Raw -Encoding UTF8
    return ([regex]::Matches($text, $pattern)).Count
}

# 1) Prefiltre 90 s AVEC l'interrupteur : la porte est que le chemin par unites nommees
#    sorte vraiment (`maps filled` et `skipped` non nuls) et que le titre entre en jeu.
& $script -Preflight -With
Add-Content -Path $log -Value "=== preflight returned $(Get-Date -Format o)"
$pre = Get-ChildItem -LiteralPath $perf -Directory -Filter '*-hachage-par-unite-preflight-r71*' |
    Where-Object { $_.Name -notlike 'saves-*' -and $_.Name -notlike 'cache-*' } |
    Sort-Object Name | Select-Object -Last 1
if ($null -eq $pre) { Add-Content -Path $log -Value 'NO-PREFLIGHT-RUN'; exit 1 }
Add-Content -Path $log -Value "preflight $($pre.FullName)"
$held = Newlines $pre.FullName 'draws/frame'
$filled = Newlines $pre.FullName 'maps filled [1-9]'
$skipped = Newlines $pre.FullName 'named-pages check skipped [1-9]'
Add-Content -Path $log -Value "lignes tenues $held, cartes remplies $filled, nommees sautees $skipped"
if ($held -lt 3) { Add-Content -Path $log -Value 'PREFLIGHT-REFUSED : pas de lignes en jeu'; exit 1 }
if ($filled -lt 1) {
    Add-Content -Path $log -Value 'PREFLIGHT-REFUSE : la carte par unites ne se remplit pas — chemin mort avec GTA6_TEX_PAGEHASH=1'
    exit 1
}

# 2) La paire : 300 s sans, 300 s avec, meme binaire, meme graine, cache chaud propre a
#    chaque course. Une seule mesure active a la fois.
& $script
Add-Content -Path $log -Value "=== sans returned $(Get-Date -Format o)"
& $script -With
Add-Content -Path $log -Value "=== avec returned $(Get-Date -Format o)"

$runs = Get-ChildItem -LiteralPath $perf -Directory -Filter '*-hachage-par-unite-r71-*' |
    Where-Object { $_.Name -notlike 'saves-*' -and $_.Name -notlike 'cache-*' } |
    Sort-Object Name
$mine = @($runs | Where-Object { ($_.Name -like '*-sans' -or $_.Name -like '*-avec') -and
        $_.Name -notlike 'saves-*' -and $_.Name -notlike 'cache-*' }) |
    Sort-Object Name
if ($mine.Count -lt 2) { Add-Content -Path $log -Value "COURSES-MANQUANTES $($mine.Count)"; exit 1 }
$env:PYTHONIOENCODING = 'utf-8'
& python (Join-Path $perf 'pagehash-r71.py') $mine[0].FullName $mine[1].FullName *>> $log
& python (Join-Path $perf 'pair-summary.py') $mine[0].FullName $mine[1].FullName *>> $log
foreach ($r in $mine) {
    Add-Content -Path $log -Value "$($r.Name) captures: $((Get-ChildItem -LiteralPath (Join-Path $r.FullName 'exact-capture') -ErrorAction SilentlyContinue).Count)"
}
Add-Content -Path $log -Value "=== r71 done $(Get-Date -Format o)"
