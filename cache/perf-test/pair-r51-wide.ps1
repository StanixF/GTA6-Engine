$ErrorActionPreference = 'Stop'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'GTA6.exe'
$keys = '45:Enter:1.5,75:Enter:1.5,105:Enter:1.5,135:Enter:1.5,160:Enter:1.5'
$harness = Join-Path $root 'cache\perf-test\run-direct-diag.ps1'
$marker = Join-Path $root 'cache\perf-test\pair-r51.progress.txt'
Set-Content -Path $marker -Value "start $(Get-Date -Format o)"

# Sur le binaire livre (sha 5fa9ee8e) l'image posee coute 310,8 ms, dont 188,4 de preparation : 117,7 ms pour
# 135,2 MB de copies et 61,5 ms pour 140,4 MB de textures, a 4 978 dessins. 135 MB passent la barre PCIe en
# ~6 ms : le temps n'est pas le transfert, c'est notre comptabilite copie par copie, faite sur le fil qui
# soumet. `GTA6_WIDE_REFRESH=1` (host.rs:8626, eteint par defaut) etale les copies d'un meme lot sur les fils
# gardes pour les instantanes, sans changer un octet de ce qui est copier. Deux courses lues seulement : 09:53
# (r24) hors jeu (3 049 ms, 7 lignes) et 10:00 (r25) sur un autre binaire, donc jamais jugees proprement.
# Une seule variable : GTA6_WIDE_REFRESH. Captures aux memes secondes des deux cotes pour prouver l'image.
foreach ($side in @('a', 'b')) {
    $clone = Join-Path $root "saves-r51$side"
    if (Test-Path -LiteralPath $clone) { Remove-Item -LiteralPath $clone -Recurse -Force }
    Copy-Item -LiteralPath (Join-Path $root 'saves') -Destination $clone -Recurse
}

if ($env:GTA6_WIDE_REFRESH) { Remove-Item Env:GTA6_WIDE_REFRESH }
& $harness -Seconds 300 -Label 'copies-sur-un-fil-r51a-livre' -Keys $keys -Engine $engine `
    -DataDir (Join-Path $root 'saves-r51a') -CaptureAt @(160, 250)
Add-Content -Path $marker -Value "wide-off-done $(Get-Date -Format o)"

$env:GTA6_WIDE_REFRESH = '1'
& $harness -Seconds 300 -Label 'copies-etalees-r51b-livre' -Keys $keys -Engine $engine `
    -DataDir (Join-Path $root 'saves-r51b') -CaptureAt @(160, 250)
Remove-Item Env:GTA6_WIDE_REFRESH
Add-Content -Path $marker -Value "wide-on-done $(Get-Date -Format o)"
Add-Content -Path $marker -Value 'pair-done'
