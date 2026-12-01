# R91 : le plafond du cache, avec le journal cette fois.
#
# r90 jouait deja la meme idee (rejouer la course de r89 sur le dossier de cache
# que cette course a fini de remplir) et son harnais a avale le tableau de
# captures : « -CaptureAt @(70, 170) » passe par « powershell -File » part en
# trois jetons et 170 atterrissait sur -LogFilter. Bilan : GTA6_LOG=170,
# stderr.log vide, 0 ligne de cadence, course rejetee par sa porte.
#
# Ce que r90 a quand meme rendu (cpu-profile.txt, meme binaire 1f522cc640f6edd3) :
#   r89 (cache a moitie vide) : 1736 images en 172,0 s = 99,1 ms l'image
#   r90 (cache chaud)         : 2184 images en 178,9 s = 81,9 ms l'image (-17,3 %)
#   CPU des six fils de programmes : 330,9 -> 246,2 ms par image (-25,6 %),
#   et leur attente passe de 16 % a 35 %.
#   Dossier de cache : +1944 pieces (r89) contre +423 pieces (r90).
# Donc : le cache reuse une partie du travail, mais les fils de traduction ne se
# taisent pas.
#
# La question qui reste, et c'est le motif de cette course : pourquoi ne se
# taisent-ils pas ? Le compteur qui y repond est dans le journal :
# « shaders from the cache and translated so far hits=? misses=? » (queue.rs:1489,
# crate::shader_cache::counts). r89 le rendait : hits=0 misses=260. Si un depart
# sur 4 660 pieces laisse encore hits=0, mon cache ne rend jamais son coup : la
# cle ne se retrouve jamais. Ce n'est plus une question de plafond, c'est un bug.
#
# Regles tenues : aucun .rs ne bouge pendant la course ; le script n'est pas
# edite apres son lancement (c'est exactement ce qui a coute r90) ; le binaire est
# re-verifie plus recent que la source et son empreinte est gravee ; le GTA6_LOG
# et le nombre de lignes de cadence sont relus dans summary.json avant tout
# chiffre ; la sonde se paye, donc ces durees sont une forme, pas un chiffre de
# livraison.
$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $perf 'r91.out.log'
Set-Content -LiteralPath $log -Value "=== r91 commence $stamp"
$env:PYTHONIOENCODING = 'utf-8'

# Exactement le binaire de r89/r90 (diagnostique, symboles a cote).
$engine = Join-Path $perf 'bin-r89-diag-20261201-125056.exe'
if (-not (Test-Path -LiteralPath $engine)) { Add-Content -LiteralPath $log -Value 'PAS DE BINAIRE R89'; exit 1 }
$sha = (Get-FileHash -LiteralPath $engine -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
$jeune = @(Get-ChildItem -LiteralPath (Join-Path $root 'sdk\Engine') -Recurse -Filter '*.rs' |
    Where-Object { $_.LastWriteTime -gt (Get-Item -LiteralPath $engine).LastWriteTime })
Add-Content -LiteralPath $log -Value ("binaire : {0} ({1} octets), {2} source(s) plus recente(s)" -f $sha, (Get-Item -LiteralPath $engine).Length, $jeune.Count)
if ($jeune.Count -gt 0) { Add-Content -LiteralPath $log -Value 'ARRETE : le binaire date davant la source'; exit 1 }
if ($sha -ne '1f522cc640f6edd3') { Add-Content -LiteralPath $log -Value ("ARRETE : empreinte {0} differente de celle de r89/r90" -f $sha); exit 1 }
(Get-Item -LiteralPath $engine).LastWriteTime = Get-Date

$label = 'cache-pleine-r91'
$sub = Get-Date -Format 'yyyyMMdd-HHmmss'
$monture = Join-Path $perf ("bin-r91-diag-{0}" -f $sub)
New-Item -ItemType Directory -Force -Path $monture | Out-Null
$binaire = Join-Path $monture 'GTA6.exe'
Copy-Item -LiteralPath $engine -Destination $binaire -Force
$pdb = Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.pdb'
if (Test-Path -LiteralPath $pdb) {
    Copy-Item -LiteralPath $pdb -Destination $monture -Force
    Add-Content -LiteralPath $log -Value ("symboles : GTA6.pdb {0} octets" -f (Get-Item -LiteralPath $pdb).Length)
} else {
    Add-Content -LiteralPath $log -Value 'SANS GTA6.pdb : le rapport redonnera des adresses'
}

# Le point de depart : le dossier que r90 a laisse, le plus rempli des trois.
$cache = Join-Path $perf ("cache-{0}-{1}" -f $label, $sub)
$data = Join-Path $perf ("saves-{0}-{1}" -f $label, $sub)
$source = Join-Path $perf 'cache-cache-chaude-r90-20261201-130114'
if (-not (Test-Path -LiteralPath $source)) { Add-Content -LiteralPath $log -Value 'PAS DE CACHE R90 A REJOUER'; exit 1 }
Add-Content -LiteralPath $log -Value ("cache de depart : {0} fichiers" -f @(Get-ChildItem -LiteralPath $source -Recurse -File).Count)
Copy-Item -LiteralPath $source -Destination $cache -Recurse
Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
$presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
Add-Content -LiteralPath $log -Value "=== course start $(Get-Date -Format o)"

# Splat : les tableaux restent des tableaux (la lecon de r90). GTA6_LOG=2 est la
# valeur qui rendait 608 lignes de cadence avant r89 ; sans elle, rien a relire.
$harnais = @{
    Seconds              = 235
    Label                = $label
    SceneId              = 'profil-r89-present-20261201-125058'
    Engine               = $binaire
    DataDir              = $data
    CacheMode            = 'warm'
    CacheDir             = $cache
    RequireGameplayAfter = 120
    MinimumDraws         = 2000
    KeysFrames           = ($presses -join ',')
    CaptureAt            = @(70, 170)
    Profile              = $true
    ProfileHz            = 500
    ProfileAfter         = 0
    ProfileFor           = 235
    ProfileEvery         = 60
    Variables            = @('GTA6_KEYS_STOP_AT_ENTRY=1', 'GTA6_LOG=2')
}
try {
    & (Join-Path $perf 'run-direct-diag.ps1') @harnais *>> (Join-Path $perf 'r91-steps.log')
    Add-Content -LiteralPath $log -Value "=== course rendue (sortie $LASTEXITCODE) $(Get-Date -Format o)"
} catch {
    Add-Content -LiteralPath $log -Value ("=== course interrompue : {0}" -f $_.Exception.Message.Split([char]10)[0])
}
$dossiers = @(Get-ChildItem -LiteralPath $perf -Directory | Where-Object { $_.Name -like ("*-{0}" -f $label) } | Sort-Object Name)
foreach ($d in $dossiers) {
    if (-not (Test-Path -LiteralPath (Join-Path $d.FullName 'summary.json'))) { continue }
    Add-Content -LiteralPath $log -Value ("dossier : {0}" -f $d.Name)
    $s = Get-Content -LiteralPath (Join-Path $d.FullName 'summary.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    Add-Content -LiteralPath $log -Value ("GTA6_LOG={0}, lignes de cadence={1}, empreinte={2}" -f $s.environment.GTA6_LOG, $s.fpsCount, $s.engineSha256.Substring(0, 16))
    Add-Content -LiteralPath $log -Value ("cache : {0} -> {1} fichiers" -f $s.cacheBeforeRun.files, $s.cacheAfterRun.files)
    foreach ($champ in 'fpsTail', 'shaderTail', 'pipelineTail') {
        $v = $s.$champ
        if ($v -is [array]) { $v = $v[-1] }
        if ($v) { Add-Content -LiteralPath $log -Value ("{0} : {1}" -f $champ, ($v -replace '\x1b\[[0-9;]*m', '')) }
    }
    $rapport = Join-Path $d.FullName 'cpu-profile.txt'
    if (Test-Path -LiteralPath $rapport) {
        Add-Content -LiteralPath $log -Value ("rapport du profileur : {0} octets" -f (Get-Item -LiteralPath $rapport).Length)
        $tete = Get-Content -LiteralPath $rapport -TotalCount 2
        Add-Content -LiteralPath $log -Value ("entete : {0}" -f $tete[1])
    } else {
        Add-Content -LiteralPath $log -Value "PAS DE RAPPORT DU PROFILEUR dans le dossier"
    }
}
Add-Content -LiteralPath $log -Value "R91-TERMINEE $(Get-Date -Format o)"
