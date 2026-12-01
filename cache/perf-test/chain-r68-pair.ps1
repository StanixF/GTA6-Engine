$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$perf = Join-Path $root 'cache\perf-test'
$log = Join-Path $perf 'view-known-r68.out.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$script = Join-Path $perf 'view-known-r67.ps1'

# La course r67 (alt) est refusee : 3 603 dessins par image sans le regime, 4 558 avec.
# A des scenes qui ne tiennent pas au meme travail, aucune mediane ne se compare. Reste
# la paire : deux courses neuvves, la meme graine, le meme script d'entrees, et le verdict
# seulement si les dessins se ressemblent (+/- 5 %).
#
# Ordre : SANS regime d'abord, AVEC ensuite. Si l'ecart va dans le sens inverse de ce que
# donnerait une derive monotone du streaming (le titre ouvre des vues de plus en plus tard
# dans la course), le gain ne sera pas du au seul ordre.
& $script -Mode 'off' -Seconds 330 -Label 'regime-vues-inconnues-r68'
Add-Content -Path $log -Value "=== off returned $(Get-Date -Format o)"
& $script -Mode '1' -Seconds 330 -Label 'regime-vues-connues-r68'
Add-Content -Path $log -Value "=== on returned $(Get-Date -Format o)"

$a = Get-ChildItem -LiteralPath $perf -Directory -Filter '*-regime-vues-inconnues-r68' |
    Sort-Object Name | Select-Object -Last 1
$b = Get-ChildItem -LiteralPath $perf -Directory -Filter '*-regime-vues-connues-r68' |
    Sort-Object Name | Select-Object -Last 1
if ($null -eq $a -or $null -eq $b) { Add-Content -Path $log -Value 'NO-COURSE-RUN'; exit 1 }
Add-Content -Path $log -Value "sans $($a.FullName)"
Add-Content -Path $log -Value "avec $($b.FullName)"
$env:PYTHONIOENCODING = 'utf-8'
& python (Join-Path $perf 'pair-summary.py') $a.FullName $b.FullName 2000 *>> $log
Add-Content -Path $log -Value "=== view-known-r68 done $(Get-Date -Format o)"
