$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$perf = Join-Path $root 'cache\perf-test'
$log = Join-Path $perf 'repetitions-r66.out.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$script = Join-Path $perf 'repeat-asks-r66.ps1'

# Une seule mesure active a la fois : le prefiltre joue, se lit, puis la course part.
& $script -Preflight
Add-Content -Path $log -Value "=== preflight returned $(Get-Date -Format o)"
$pre = Get-ChildItem -LiteralPath $perf -Directory -Filter '*-repetitions-preflight-r66' |
    Sort-Object Name | Select-Object -Last 1
if ($null -eq $pre) { Add-Content -Path $log -Value 'NO-PREFLIGHT-RUN'; exit 1 }
Add-Content -Path $log -Value "preflight $($pre.FullName)"
$text = Get-Content -LiteralPath (Join-Path $pre.FullName 'stderr.log') -Raw -Encoding UTF8
$lines = ([regex]::Matches($text, 'of those askings')).Count
$held = ([regex]::Matches($text, 'draws/frame')).Count
Add-Content -Path $log -Value "lignes de repetitions $lines, lignes de stats $held (attendu > 0)"
if ($lines -lt 1) { Add-Content -Path $log -Value 'PREFLIGHT-REFUSED : ma ligne ne sort pas'; exit 1 }

& $script
Add-Content -Path $log -Value "=== course returned $(Get-Date -Format o)"
$run = Get-ChildItem -LiteralPath $perf -Directory -Filter '*-repetitions-de-mes-demandes-r66' |
    Sort-Object Name | Select-Object -Last 1
if ($null -eq $run) { Add-Content -Path $log -Value 'NO-COURSE-RUN'; exit 1 }
Add-Content -Path $log -Value "course $($run.FullName)"
$text = Get-Content -LiteralPath (Join-Path $run.FullName 'stderr.log') -Raw -Encoding UTF8
Add-Content -Path $log -Value ("lignes de repetitions " +
    ([regex]::Matches($text, 'of those askings')).Count)
$env:PYTHONIOENCODING = 'utf-8'
& python (Join-Path $perf 'refresh-split-read.py') $run.FullName *>> $log
Add-Content -Path $log -Value "=== repetitions-r66 done $(Get-Date -Format o)"
