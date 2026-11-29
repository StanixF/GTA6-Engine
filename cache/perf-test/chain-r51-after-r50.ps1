$ErrorActionPreference = 'Stop'
$root = 'D:\Grand Theft Auto VI'
$marker = Join-Path $root 'cache\perf-test\trafic-par-image-r50.progress.txt'
$pair = Join-Path $root 'cache\perf-test\pair-r51-wide.ps1'

# Une seule mesure a la fois : la course d'anatomie (b7encpq7j) joue jusqu'a ~16:17:54. Celle-ci attend sa fin
# reelle (le marqueur « run-done », pas un horodatage) avant de lancer la paire GTA6_WIDE_REFRESH, pour que les
# deux courses ne se chevauchent jamais sur la carte. Garde-fou : sortie au bout de 15 minutes.
$deadline = (Get-Date).AddMinutes(15)
while ((Get-Date) -lt $deadline) {
    if ((Test-Path -LiteralPath $marker) -and
        ((Get-Content -LiteralPath $marker -Raw) -match 'run-done')) { break }
    Start-Sleep -Seconds 15
}
if ((Get-Date) -ge $deadline) { throw 'r50 never reported run-done within 15 minutes' }
if (Get-Process -Name 'GTA6' -ErrorAction SilentlyContinue) { throw 'a game process is still alive' }
& $pair
