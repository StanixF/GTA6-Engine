$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$perf = Join-Path $root 'cache\perf-test'
$log = Join-Path $perf 'prix-et-saut-r69.out.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$script = Join-Path $perf 'grouping-prey-r69.ps1'

# Une seule mesure active a la fois : le prefiltre joue, se lit, puis la course part.
& $script -Preflight
Add-Content -Path $log -Value "=== preflight returned $(Get-Date -Format o)"
$pre = Get-ChildItem -LiteralPath $perf -Directory -Filter '*-prix-et-saut-preflight-r69' |
    Sort-Object Name | Select-Object -Last 1
if ($null -eq $pre) { Add-Content -Path $log -Value 'NO-PREFLIGHT-RUN'; exit 1 }
Add-Content -Path $log -Value "preflight $($pre.FullName)"
$text = Get-Content -LiteralPath (Join-Path $pre.FullName 'stderr.log') -Raw -Encoding UTF8
$loss = ([regex]::Matches($text, 'repeated a window this frame had already reset')).Count
$cost = ([regex]::Matches($text, 'asking price by window size')).Count
$held = ([regex]::Matches($text, 'draws/frame')).Count
Add-Content -Path $log -Value "lignes de perte $loss, lignes de prix $cost, lignes de stats $held"
if ($loss -lt 1 -or $cost -lt 1) {
    Add-Content -Path $log -Value 'PREFLIGHT-REFUSED : mes nouvelles lignes ne sortent pas'
    exit 1
}

& $script
Add-Content -Path $log -Value "=== course returned $(Get-Date -Format o)"
$run = Get-ChildItem -LiteralPath $perf -Directory -Filter '*-prix-et-saut-r69' |
    Sort-Object Name | Select-Object -Last 1
if ($null -eq $run) { Add-Content -Path $log -Value 'NO-COURSE-RUN'; exit 1 }
Add-Content -Path $log -Value "course $($run.FullName)"
$env:PYTHONIOENCODING = 'utf-8'
& python (Join-Path $perf 'ask-cost-read.py') $run.FullName *>> $log
Add-Content -Path $log -Value "=== prix-et-saut-r69 done $(Get-Date -Format o)"
