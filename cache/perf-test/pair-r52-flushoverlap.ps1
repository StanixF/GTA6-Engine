$ErrorActionPreference = 'Stop'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'GTA6.exe'
$keys = '45:Enter:1.5,75:Enter:1.5,105:Enter:1.5,135:Enter:1.5,160:Enter:1.5'
$harness = Join-Path $root 'cache\perf-test\run-direct-diag.ps1'
$marker = Join-Path $root 'cache\perf-test\pair-r52.progress.txt'
Set-Content -Path $marker -Value "start $(Get-Date -Format o)"

# L'anatomie du 29/11 (…-anatomie-trafic-diag-r50, build de diagnostic, image posee, 23 lectures) : ~19 500
# rafraichissements par image pour ~6 980 Mo demandes, ~6 846 Mo controles dont 98,1 % inchanges, ~14 200 copies
# du titre, et ~39,1 ms de notes + 27,9 ms d'appels-kernel pour les faire. La cause est dans `title_wrote` :
# chacune des ~14 200 copies reclame TOUT le liste des rafraichissements en attente de la soumission, soit ~2,7 us
# par copie. `GTA6_FLUSH_OVERLAP=1` (host.rs, eteint par defaut) ne plus faire passer que ceux dont la plage est
# vraiment ecrite : une copie hors de la plage ne peut changer un octet de ce que le rafraichissement lit, il
# attend la vidange suivante ou celle de fin de soumission (host.rs:6886), qui les fait tous. Aucun pixel, aucun
# octet envoye a la carte ne change. Une seule variable. Captures aux memes secondes pour prouver l'image.
foreach ($side in @('a', 'b')) {
    $clone = Join-Path $root "saves-r52$side"
    if (Test-Path -LiteralPath $clone) { Remove-Item -LiteralPath $clone -Recurse -Force }
    Copy-Item -LiteralPath (Join-Path $root 'saves') -Destination $clone -Recurse
}

if ($env:GTA6_FLUSH_OVERLAP) { Remove-Item Env:GTA6_FLUSH_OVERLAP }
& $harness -Seconds 300 -Label 'vidange-complete-r52a-neuf' -Keys $keys -Engine $engine `
    -DataDir (Join-Path $root 'saves-r52a') -CaptureAt @(160, 250)
Add-Content -Path $marker -Value "flush-all-done $(Get-Date -Format o)"

$env:GTA6_FLUSH_OVERLAP = '1'
& $harness -Seconds 300 -Label 'vidange-sur-plage-r52b-neuf' -Keys $keys -Engine $engine `
    -DataDir (Join-Path $root 'saves-r52b') -CaptureAt @(160, 250)
Remove-Item Env:GTA6_FLUSH_OVERLAP
Add-Content -Path $marker -Value "flush-overlap-done $(Get-Date -Format o)"
Add-Content -Path $marker -Value 'pair-done'
