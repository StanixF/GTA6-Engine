$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$perf = Join-Path $root 'cache\perf-test'
$log = Join-Path $perf 'plafond-flux-r70.out.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$script = Join-Path $perf 'stream-ceiling-r70.ps1'

# Une seule mesure active a la fois : le prefiltre joue, se lit, puis la course part.
& $script -Preflight
Add-Content -Path $log -Value "=== preflight returned $(Get-Date -Format o)"
$pre = Get-ChildItem -LiteralPath $perf -Directory -Filter '*-plafond-flux-preflight-r70' |
    Sort-Object Name | Select-Object -Last 1
if ($null -eq $pre) { Add-Content -Path $log -Value 'NO-PREFLIGHT-RUN'; exit 1 }
Add-Content -Path $log -Value "preflight $($pre.FullName)"
$text = Get-Content -LiteralPath (Join-Path $pre.FullName 'stderr.log') -Raw -Encoding UTF8
$lines = ([regex]::Matches($text, 'stream ceiling, submissions')).Count
$held = ([regex]::Matches($text, 'draws/frame')).Count
Add-Content -Path $log -Value "lignes de plafond $lines, lignes de stats $held"
if ($lines -lt 3) {
    Add-Content -Path $log -Value 'PREFLIGHT-REFUSED : ma ligne de plafond ne sort pas'
    exit 1
}

& $script
Add-Content -Path $log -Value "=== course returned $(Get-Date -Format o)"
$run = Get-ChildItem -LiteralPath $perf -Directory -Filter '*-plafond-flux-r70' |
    Sort-Object Name | Select-Object -Last 1
if ($null -eq $run) { Add-Content -Path $log -Value 'NO-COURSE-RUN'; exit 1 }
Add-Content -Path $log -Value "course $($run.FullName)"
$env:PYTHONIOENCODING = 'utf-8'
& python (Join-Path $perf 'stream-ceil-read.py') $run.FullName *>> $log
Add-Content -Path $log -Value "=== plafond-flux-r70 done $(Get-Date -Format o)"
