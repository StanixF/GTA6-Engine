$ErrorActionPreference = 'Stop'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'GTA6.exe'
$keys = '45:Enter:1.5,75:Enter:1.5,105:Enter:1.5,135:Enter:1.5,160:Enter:1.5'
$harness = Join-Path $root 'cache\perf-test\run-direct-diag.ps1'
$marker = Join-Path $root 'cache\perf-test\pair-r53.progress.txt'
Set-Content -Path $marker -Value "start $(Get-Date -Format o)"

# Le poste textures est le deuxieme porteur de la preparation : 61,5 ms pour 140,4 MB a l'image posee du binaire
# joue (controle ÷1 du 29/11 soir). La cause est nommee dans texture.rs : ~190 textures n'ont AUCUN detecteur
# (ni surveillance d'ecriture, ni vue gardee : ce sont les tas prives du titre) - `writes(guarded=true)` rend
# `None` parce que `is_view` ne voit que du MEM_MAPPED. Elles sont donc hachees ENTIERS a chaque refresh « au cas
# ou », pour ~98,5 % d'octets inchanges. `GTA6_TEX_TURN=1` (eteint par defaut) ne les hache plus qu'a son tour, un
# frame sur `GTA6_TEX_HASH_EVERY` (defaut 8) par leur adresse : le compromis deja livré pour les vues gardees.
# Prix : un changement reel est vu avec au plus 8 images de retard ; aucun octet envoye a la carte ne change quand
# la texture ne change pas.
#
# Deja joue le 27/11, mais dans un AUTRE regime (÷4, fenetre, build de diagnostic) : 188-194 -> 175,9-181,0 ms,
# texturesMs 50 -> 12,6, preparing 140 -> 99-103, et carte montee de 27-33 -> 55-62. Jamais juge sur le binaire
# joué en scene posee a ÷1 - et l'archive du 27/11 a deja menti une fois (regle « la comparaison ne vaut qu'au sein
# d'une meme chaine »). Une seule variable : GTA6_TEX_TURN.
#
# Troisieme course, seule, avec captures : une paire enchaînee ne met jamais la fenetre au premier plan (prouve
# r44/r45/r51/r52), donc le jugement a l'oeil du retard de 8 images ne peut sortir que d'une course seule.
foreach ($side in @('a', 'b')) {
    $clone = Join-Path $root "saves-r53$side"
    if (Test-Path -LiteralPath $clone) { Remove-Item -LiteralPath $clone -Recurse -Force }
    Copy-Item -LiteralPath (Join-Path $root 'saves') -Destination $clone -Recurse
}

# Regle gravee du 26/11 : une relance presque immediate apres une session tuee meurt en 7-57 s avec
# « window closed: suspending the title ». On laisse le titre finir de se suspendre, puis 45 s de repos.
function Wait-Quiescent {
    $tries = 0
    while (@(Get-Process GTA6 -ErrorAction SilentlyContinue).Count -gt 0 -and $tries -lt 24) {
        Start-Sleep -Seconds 5; $tries += 1
    }
    Start-Sleep -Seconds 45
}

if ($env:GTA6_TEX_TURN) { Remove-Item Env:GTA6_TEX_TURN }
& $harness -Seconds 300 -Label 'textures-hachees-chaque-image-r53a-livre' -Keys $keys -Engine $engine `
    -DataDir (Join-Path $root 'saves-r53a') -CaptureAt @(160, 250)
Add-Content -Path $marker -Value "tex-turn-off-done $(Get-Date -Format o)"
Wait-Quiescent

$env:GTA6_TEX_TURN = '1'
& $harness -Seconds 300 -Label 'textures-par-tour-r53b-livre' -Keys $keys -Engine $engine `
    -DataDir (Join-Path $root 'saves-r53b') -CaptureAt @(160, 250)
Add-Content -Path $marker -Value "tex-turn-on-done $(Get-Date -Format o)"
Wait-Quiescent

& $harness -Seconds 360 -Label 'textures-par-tour-r53c-visuel' -Keys $keys -Engine $engine `
    -DataDir (Join-Path $root 'saves-r53b') -CaptureAt @(150, 200, 250, 300, 340)
Remove-Item Env:GTA6_TEX_TURN
Add-Content -Path $marker -Value "tex-turn-visual-done $(Get-Date -Format o)"
Add-Content -Path $marker -Value 'pair-done'
