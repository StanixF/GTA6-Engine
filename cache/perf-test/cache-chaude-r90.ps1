# R90 : mes programmes sont-ils traduits deux fois ?
#
# Ce que dit le rapport du profileur r89 (cpu-profile.txt, meme exe, meme scene) :
#
#   PIPELINE WORKERS : 6 fils, 594,6 ms par image dont 331,0 ms SUR UN PROCESSEUR
#   soit 56 % du temps de fil et, rapporte a l'image de 99,1 ms, 3,3 coeurs.
#   Dans ces piles : nvgpucomp64.dll et nvwgf2umx.dll (le compileur du pilote),
#   NtCreateFile / NtWriteFile / NtFlushBuffersFile / NtFreeVirtualMemory.
#
# Et les compteurs de la course : « 5042 shader containers 72 MB, 111 translations
# 7 MB » a 20 s, « 19105 shader containers 189 MB, 1740 translations 166 MB » a la
# fin ; « shads from the cache and translated so far hits=0 misses=260 » ; le
# dossier de cache passe de 2 293 fichiers (531 Mo) a 4 237 (719 Mo) PENDANT la
# course. Autrement dit : mon cache part a moitie rempli, se remplit encore de
# 1 944 pieces, et ne rend aucun coup pour 260 recherches.
#
# La question est donc celle du plafond : si je rejoue LA MEME course sur le dossier
# de cache que cette course a fini de remplir, est-ce que les fils de traduction
# se taisent, et est-ce que mon image baisse ?
#
# Rien n'est change d'autre : meme binaire diagnostique (copie r89, empreinte
# identique), meme scene, meme seeding de touches, meme save fraiche, meme
# duree, meme profileur. Seul le point de depart du cache differe.
#
# Regles tenues : pas un .rs ne bouge pendant la course ; la copie du binaire est
# vérifiée plus recente que la source ; le dossier de course est ouvert avant que
# quoi que ce soit soit cite ; la sonde se paye, donc le chiffre de r90 est une
# forme, pas un chiffre de livraison.
#
# Difference avec r89 assumee : le binaire est renoamme GTA6.exe et pose a cote de
$pdb = Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.pdb'
# donnait que des adresses. Les octets du binaire restent ceux de r89.
$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $perf 'r90.out.log'
Set-Content -LiteralPath $log -Value "=== r90 commence $stamp"
$env:PYTHONIOENCODING = 'utf-8'

# Le binaire exactement joue par r89.
$engine = Join-Path $perf 'bin-r89-diag-20261201-125056.exe'
if (-not (Test-Path -LiteralPath $engine)) { Add-Content -LiteralPath $log -Value 'PAS DE BINAIRE R89'; exit 1 }
$sha = (Get-FileHash -LiteralPath $engine -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
$jeune = @(Get-ChildItem -LiteralPath (Join-Path $root 'sdk\Engine') -Recurse -Filter '*.rs' |
    Where-Object { $_.LastWriteTime -gt (Get-Item -LiteralPath $engine).LastWriteTime })
Add-Content -LiteralPath $log -Value ("binaire r89 : {0} ({1} octets), {2} source(s) plus recente(s)" -f $sha, (Get-Item -LiteralPath $engine).Length, $jeune.Count)
if ($jeune.Count -gt 0) { Add-Content -LiteralPath $log -Value 'ARRETE : le binaire date davant la source'; exit 1 }
(Get-Item -LiteralPath $engine).LastWriteTime = Get-Date

$label = 'cache-chaude-r90'
$sub = Get-Date -Format 'yyyyMMdd-HHmmss'
$monture = Join-Path $perf ("bin-r90b-diag-{0}" -f $sub)
New-Item -ItemType Directory -Force -Path $monture | Out-Null
$binaire = Join-Path $monture 'GTA6.exe'
Copy-Item -LiteralPath $engine -Destination $binaire -Force
$pdb = Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.pdb'
if (Test-Path -LiteralPath $pdb) {
    Copy-Item -LiteralPath $pdb -Destination $monture -Force
    Add-Content -LiteralPath $log -Value ("symboles : GTA6.pdb {0} octets a cote du binaire" -f (Get-Item -LiteralPath $pdb).Length)
} else {
    Add-Content -LiteralPath $log -Value 'SANS GTA6.pdb : le rapport redonnera des adresses'
}
$cache = Join-Path $perf ("cache-{0}-{1}" -f $label, $sub)
$data = Join-Path $perf ("saves-{0}-{1}" -f $label, $sub)
$source = Join-Path $perf 'cache-profil-r89-present-20261201-125058'
if (-not (Test-Path -LiteralPath $source)) { Add-Content -LiteralPath $log -Value 'PAS DE CACHE R89 A REJOUER'; exit 1 }
Add-Content -LiteralPath $log -Value ("cache de depart : {0} fichiers" -f @(Get-ChildItem -LiteralPath $source -Recurse -File).Count)
Copy-Item -LiteralPath $source -Destination $cache -Recurse
Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
$presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
Add-Content -LiteralPath $log -Value "=== course start $(Get-Date -Format o)"

# Le harnais est appele EN SESSION, avec un splat : passe par
# « powershell -File », « -CaptureAt @(70, 170) » partait en trois jetons et 170
# atterrissait sur -LogFilter (course 20261201-130119 : GTA6_LOG=170, donc
# stderr.log vide, donc 0 ligne de cadence). Le splat garde les tableaux entiers.
$harnais = @{
    Seconds             = 235
    Label               = $label
    SceneId             = 'profil-r89-present-20261201-125058'
    Engine              = $binaire
    DataDir             = $data
    CacheMode           = 'warm'
    CacheDir            = $cache
    RequireGameplayAfter = 120
    MinimumDraws        = 2000
    KeysFrames          = ($presses -join ',')
    CaptureAt           = @(70, 170)
    Profile             = $true
    ProfileHz           = 500
    ProfileAfter        = 0
    ProfileFor          = 235
    ProfileEvery        = 60
    Variables           = @('GTA6_KEYS_STOP_AT_ENTRY=1')
}
try {
    & (Join-Path $perf 'run-direct-diag.ps1') @harnais *>> (Join-Path $perf 'r90-steps.log')
    Add-Content -LiteralPath $log -Value "=== course rendue (sortie $LASTEXITCODE) $(Get-Date -Format o)"
} catch {
    Add-Content -LiteralPath $log -Value ("=== course interrompue : {0}" -f $_.Exception.Message.Split([char]10)[0])
}
$dossiers = @(Get-ChildItem -LiteralPath $perf -Directory | Where-Object { $_.Name -like ("*-{0}-*" -f $sub) -or $_.Name -like ("*-{0}" -f $label) } | Sort-Object Name)
foreach ($d in $dossiers) {
    if (Test-Path -LiteralPath (Join-Path $d.FullName 'summary.json')) {
        Add-Content -LiteralPath $log -Value ("dossier : {0}" -f $d.Name)
        $s = Get-Content -LiteralPath (Join-Path $d.FullName 'summary.json') -Raw -Encoding UTF8 | ConvertFrom-Json
        Add-Content -LiteralPath $log -Value ("lignes de cadence : {0}, FPS de log : {1}" -f $s.fpsCount, $s.environment.GTA6_LOG)
        $rapport = Join-Path $d.FullName 'cpu-profile.txt'
        if (Test-Path -LiteralPath $rapport) {
            Add-Content -LiteralPath $log -Value ("rapport du profileur : {0} octets" -f (Get-Item -LiteralPath $rapport).Length)
        } else {
            Add-Content -LiteralPath $log -Value "PAS DE RAPPORT DU PROFILEUR dans le dossier"
        }
    }
}
Add-Content -LiteralPath $log -Value "R90-TERMINEE $(Get-Date -Format o)"
