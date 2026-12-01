$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$perf = Join-Path $root 'cache\perf-test'
$log = Join-Path $perf 'view-known-r67.out.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$script = Join-Path $perf 'view-known-r67.ps1'

# Une seule mesure active a la fois : le prefiltre joue, se lit, puis la course part.
& $script -Preflight
Add-Content -Path $log -Value "=== preflight returned $(Get-Date -Format o)"
$pre = Get-ChildItem -LiteralPath $perf -Directory -Filter '*-regime-vues-connues-alt-preflight-r67' |
    Sort-Object Name | Select-Object -Last 1
if ($null -eq $pre) { Add-Content -Path $log -Value 'NO-PREFLIGHT-RUN'; exit 1 }
Add-Content -Path $log -Value "preflight $($pre.FullName)"
$text = Get-Content -LiteralPath (Join-Path $pre.FullName 'stderr.log') -Raw -Encoding UTF8
$flips = ([regex]::Matches($text, 'view memory stays known while its guard is open')).Count
$held = ([regex]::Matches($text, 'draws/frame')).Count
Add-Content -Path $log -Value "bascules de regime $flips, lignes de stats $held (attendu > 1 bascule)"
if ($flips -lt 2) { Add-Content -Path $log -Value 'PREFLIGHT-REFUSED : pas de bascules lues'; exit 1 }

& $script
Add-Content -Path $log -Value "=== course returned $(Get-Date -Format o)"
$run = Get-ChildItem -LiteralPath $perf -Directory -Filter '*-regime-vues-connues-alt-r67' |
    Sort-Object Name | Select-Object -Last 1
if ($null -eq $run) { Add-Content -Path $log -Value 'NO-COURSE-RUN'; exit 1 }
Add-Content -Path $log -Value "course $($run.FullName)"
$env:PYTHONIOENCODING = 'utf-8'
& python (Join-Path $perf 'view-known-read.py') $run.FullName *>> $log
Add-Content -Path $log -Value "=== view-known-r67 done $(Get-Date -Format o)"
