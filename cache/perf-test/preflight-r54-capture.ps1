$ErrorActionPreference = 'Stop'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'GTA6.exe'
$keys = '30:Enter:1.5,55:Enter:1.5,80:Enter:1.5,105:Enter:1.5'
$harness = Join-Path $root 'cache\perf-test\run-direct-diag.ps1'
$marker = Join-Path $root 'cache\perf-test\preflight-r54.progress.txt'
Set-Content -Path $marker -Value "start $(Get-Date -Format o)"

# Les captures du harnais échouent depuis r44 avec « GTA6 could not be brought to
# the foreground » : Windows refuse SetForegroundWindow à un thread qui ne tient
# pas le verrou du premier plan, et `CopyFromScreen` ne prend alors que le bureau.
# r53a a eu ses deux images (verrou libre), r53b et r53c ont tout perdu. TryForeground
# joint désormais la file d'entrée du thread au premier plan et tappe ALT, les deux
# voies documentées pour passer. Conséquence à prouver avant toute course visuelle :
# quatre images prises pendant le roulage, avec le tour des textures déjà allumé
# (=1), pour lire la seule dette qui bloque l'adoption du défaut.
$clone = Join-Path $root 'saves-r54'
if (Test-Path -LiteralPath $clone) { Remove-Item -LiteralPath $clone -Recurse -Force }
Copy-Item -LiteralPath (Join-Path $root 'saves') -Destination $clone -Recurse

$env:GTA6_TEX_TURN = '1'
try {
    & $harness -Seconds 130 -Label 'captures-corrigees-r54a' -Keys $keys -Engine $engine `
        -DataDir $clone -CaptureAt @(40, 70, 100, 120)
} finally {
    Remove-Item Env:GTA6_TEX_TURN
}
Add-Content -Path $marker -Value 'preflight-done'
