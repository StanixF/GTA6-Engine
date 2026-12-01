# R89 : ou dort mon fil de rendu hors de mon appel de present ?
#
# Ce que la marche r88 a laisse (vidange-present-r88-refus-1er-decembre.txt) :
#
#   image 884 ms = present 580 ms + 279 ms ailleurs, dont 0 a 16 ms de processeur
#
# Mon fil de rendu passe donc ~280 ms par image sans tourner et sans etre dans un
# appel que je chronometre (listes 0,0 ms, soumissions 4,5 ms, cadence 0,0 ms). Et la
# taille de mon present ne correle pas avec la duree de l'image (r = +0,11 a +0,29
# pour 65 % de sa moyenne) : le present est l'endroit ou j'attends, pas la raison.
#
# Mon moteur sait nommer ces endroits : crate::profile (GTA6_PROFILE=1, builds
# diagnostiques) suspend chaque fil 500 fois par seconde, marche la pile avec les
# donnees de deroulement des images, et rend par role de fil ses fonctions
# d'attente, la fonction a nous qui attend, et son temps par image presentee.
#
# Je ne change AUCUN code ici : je joue le build diagnostique de l'arbre courant
# (aucun .rs plus recent que son exe) sur une course COURTE de 240 s, le titre
# s'arretant seul vers 244 s. Les chiffres de duree ne sont pas des chiffres de
# livraison : la sonde se paye (r86 : +5,5 %). Seule la forme m'interesse.
$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$log = Join-Path $perf 'r89.out.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
Set-Content -LiteralPath $log -Value "=== r89 commence $stamp"
$env:PYTHONIOENCODING = 'utf-8'

$engine = Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.exe'
if (-not (Test-Path -LiteralPath $engine)) { Add-Content -LiteralPath $log -Value 'PAS DE BUILD DIAGNOSTIQUE'; exit 1 }
$sha = (Get-FileHash -LiteralPath $engine -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
$jeune = @(Get-ChildItem -LiteralPath (Join-Path $root 'sdk\Engine') -Recurse -Filter '*.rs' |
    Where-Object { $_.LastWriteTime -gt (Get-Item -LiteralPath $engine).LastWriteTime })
Add-Content -LiteralPath $log -Value ("diagnostique : {0} ({1} octets), {2} source(s) plus recente(s)" -f $sha, (Get-Item -LiteralPath $engine).Length, $jeune.Count)
if ($jeune.Count -gt 0) { Add-Content -LiteralPath $log -Value 'ARRETE : le build date davant la source'; exit 1 }
$shared = Join-Path $perf ("bin-r89-diag-{0}.exe" -f $stamp)
Copy-Item -LiteralPath $engine -Destination $shared -Force
(Get-Item -LiteralPath $shared).LastWriteTime = Get-Date

$label = 'profil-r89-present'
$sub = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $perf ("cache-{0}-{1}" -f $label, $sub)
$data = Join-Path $perf ("saves-{0}-{1}" -f $label, $sub)
Copy-Item -LiteralPath (Join-Path $perf 'cache-pref-cut') -Destination $cache -Recurse
Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
$presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
Add-Content -LiteralPath $log -Value "=== course start $(Get-Date -Format o)"
try {
    & (Join-Path $perf 'run-direct-diag.ps1') `
        -Seconds 235 `
        -Label $label `
        -SceneId "$label-$sub" `
        -Engine $shared `
        -DataDir $data `
        -CacheMode 'warm' `
        -CacheDir $cache `
        -RequireGameplayAfter 120 `
        -MinimumDraws 2000 `
        -KeysFrames ($presses -join ',') `
        -CaptureAt @(70, 170) `
        -Profile `
        -ProfileHz 500 `
        -ProfileAfter 0 `
        -ProfileFor 235 `
        -ProfileEvery 60 `
        -Variables @('GTA6_KEYS_STOP_AT_ENTRY=1') *>> (Join-Path $perf 'r89-steps.log')
    Add-Content -LiteralPath $log -Value "=== course rendue (sortie $LASTEXITCODE) $(Get-Date -Format o)"
} catch {
    Add-Content -LiteralPath $log -Value ("=== course interrompue : {0}" -f $_.Exception.Message.Split([char]10)[0])
}
$dossier = @(Get-ChildItem -LiteralPath $perf -Directory | Where-Object { $_.Name -like "*-$label" } | Sort-Object Name)
if ($dossier.Count -gt 0) {
    Add-Content -LiteralPath $log -Value ("dossier : {0}" -f $dossier[-1].Name)
    $rapport = Join-Path $dossier[-1].FullName 'cpu-profile.txt'
    if (Test-Path -LiteralPath $rapport) {
        Add-Content -LiteralPath $log -Value ("rapport du profileur : {0} octets" -f (Get-Item -LiteralPath $rapport).Length)
    } else {
        Add-Content -LiteralPath $log -Value "PAS DE RAPPORT DU PROFILEUR dans le dossier"
    }
}
Add-Content -LiteralPath $log -Value "R89-TERMINEE $(Get-Date -Format o)"
