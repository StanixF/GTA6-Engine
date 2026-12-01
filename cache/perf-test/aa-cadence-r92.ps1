# R92 : ma porte de cadence se calibre-t-elle sur elle-meme ? (paire A/A)
#
# Le 1er decembre, ma porte de cadence a rendu deux fois un faux verdict :
#   - r88 : mes images longues disaient -2,6 % (refus) et mes lignes de cadence
#     +15,4 % (acceptation) sur les MEMES dossiers ;
#   - r90 et r91 : 0 ligne de cadence lues, donc porte refusee, alors que les deux
#     cours etaient bien entrees en jeu (leurs captures le prouvent).
# Et mon A/A du 1er decembre (deux cours du meme binaire, meme graine, meme cache)
# n'a jamais rendu un differentiel nul : 7 862 dessins contre 3 845 a l'ecart 5.
#
# Cette marche ne teste donc AUCUNE idee d'optimisation. Elle joue DEUX FOIS la
# meme course, au meme endroit, et mesure le prix du hasard :
#   1. chaque cote passe-t-il ma porte (fpsCount > 0, firstQualifiedSecond non nul,
#      MinimumDraws = 2 000) ;
#   2. quel ecart de cadence mediane sort d'une paire SANS variable (cadence-paire.py,
#      plancher 2 000, apparie par volume de dessins) ;
#   3. quel ecart de pixels sort des captures posees aux memes secondes ;
#   4. ce que mon profileur ne voit pas : aucun des deux cotes ne le porte (la sonde
#      se paye, et cette marche doit ressembler au jeu que je joue).
#
# Regles tenues : ce fichier n'est pas edite apres son lancement ; aucun .rs ne
# bouge pendant la course ; le binaire est rebati puis verifie plus recent que la
# source, et son empreinte est gravee dans les deux summary.json ; les deux cotes
# partagent la MEMME copie du cache sature laisse par r91 (4 684 pieces), copiez
# deux fois ; une seule course active a la fois.
$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $perf ("r92-aa-{0}.out.log" -f $stamp)
Set-Content -LiteralPath $log -Value "=== r92 commence $stamp"
$env:PYTHONIOENCODING = 'utf-8'

function Ecrie($t) { Add-Content -LiteralPath $log -Value $t }

# 0. Un seul mesureur a la fois.
$vivants = @(Get-Process -Name 'GTA6' -ErrorAction SilentlyContinue)
if ($vivants.Count -gt 0) { Ecrie 'ARRETE : une course GTA6 tourne deja'; exit 1 }

# 1. Bati maintenant, pas herite : la source a bouge a 13:47 (trois lignes de
#    blancs), donc le binaire de r89-r91 ne serait plus menable sans tricher.
# Le build se joue ICI, pas via build-diag.ps1 : ce dernier pose
# $ErrorActionPreference='Stop', et la 1re ligne de progres de cargo ("Compiling
# gta6-platform", ecrite sur stderr) y devient une erreur terminante. C'est ce qui a
# tue le lancement de 14:06 : le script est mort a l'appel, cargo arrete en plein
# travail, aucune course jouee. Avec Continue, les lignes de progres vont au log.
Ecrie "=== build diag start $(Get-Date -Format o)"
$env:RUSTUP_TOOLCHAIN = '1.98.1'
$env:CARGO_TARGET_DIR = Join-Path $root 'sdk\Build\rust-diag'
& cargo build --profile diag --features diagnostics --manifest-path (Join-Path $root 'sdk\Engine\Cargo.toml') -p gta6 *>> $log
Ecrie ("=== cargo sortie {0}" -f $LASTEXITCODE)
if ($LASTEXITCODE -ne 0) { Ecrie 'ARRETE : cargo build rouge'; exit 1 }
$diag = Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.exe'
if (-not (Test-Path -LiteralPath $diag)) { Ecrie 'ARRETE : pas de GTA6.exe diagnostique'; exit 1 }
$jeune = @(Get-ChildItem -LiteralPath (Join-Path $root 'sdk\Engine') -Recurse -Filter '*.rs' |
    Where-Object { $_.LastWriteTime -gt (Get-Item -LiteralPath $diag).LastWriteTime })
Ecrie ("binaire : {0} octets, {1} source(s) plus recente(s)" -f (Get-Item -LiteralPath $diag).Length, $jeune.Count)
if ($jeune.Count -gt 0) { Ecrie 'ARRETE : le binaire date davant la source'; exit 1 }

# 2. Deux montures, memes octets, memes symboles.
$pdb = Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.pdb'
$montures = @{}
foreach ($cote in 'a', 'b') {
    $d = Join-Path $perf ("bin-r92-{0}-{1}" -f $cote, $stamp)
    New-Item -ItemType Directory -Force -Path $d | Out-Null
    Copy-Item -LiteralPath $diag -Destination (Join-Path $d 'GTA6.exe') -Force
    if (Test-Path -LiteralPath $pdb) { Copy-Item -LiteralPath $pdb -Destination $d -Force }
    $montures[$cote] = Join-Path $d 'GTA6.exe'
    Ecrie ("monture {0} : {1}" -f $cote, (Get-FileHash -LiteralPath $montures[$cote] -Algorithm SHA256).Hash.Substring(0, 16))
}

# 3. Le meme point de depart, copie deux fois : le cache le plus sature que j'aie.
$source = Join-Path $perf 'cache-cache-pleine-r91-20261201-131553'
if (-not (Test-Path -LiteralPath $source)) { Ecrie 'ARRETE : pas de cache r91 a dupliquer'; exit 1 }
Ecrie ("cache de depart : {0} fichiers" -f @(Get-ChildItem -LiteralPath $source -Recurse -File).Count)
$caches = @{}
$dataDirs = @{}
foreach ($cote in 'a', 'b') {
    $c = Join-Path $perf ("cache-r92-{0}-{1}" -f $cote, $stamp)
    $s = Join-Path $perf ("saves-r92-{0}-{1}" -f $cote, $stamp)
    Copy-Item -LiteralPath $source -Destination $c -Recurse
    Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $s -Recurse
    $caches[$cote] = $c
    $dataDirs[$cote] = $s
    Ecrie ("cote {0} : cache {1} fichiers" -f $cote, @(Get-ChildItem -LiteralPath $c -Recurse -File).Count)
}
$presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })

# 4. Les deux courses, en sequence, memes reglages sauf le dossier.
foreach ($cote in 'a', 'b') {
    $harnais = @{
        Seconds              = 300
        Label                = ("aa-cadence-r92-{0}" -f $cote)
        SceneId              = ("aa-cadence-r92-{0}-{1}" -f $cote, $stamp)
        Engine               = $montures[$cote]
        DataDir              = $dataDirs[$cote]
        CacheMode            = 'warm'
        CacheDir             = $caches[$cote]
        RequireGameplayAfter = 120
        MinimumDraws         = 2000
        KeysFrames           = ($presses -join ',')
        CaptureAt            = @(60, 150, 240)
        Variables            = @('GTA6_KEYS_STOP_AT_ENTRY=1')
    }
    Ecrie "=== course $cote start $(Get-Date -Format o)"
    try {
        & (Join-Path $perf 'run-direct-diag.ps1') @harnais *>> $log
        Ecrie "=== course $cote rendue (sortie $LASTEXITCODE) $(Get-Date -Format o)"
    } catch {
        Ecrie ("=== course $cote interrompue : {0}" -f $_.Exception.Message.Split([char]10)[0])
    }
}

# 5. Relecture des deux dossiers : ma porte, mon empreinte, ma fenetre.
$dossiers = @{}
foreach ($cote in 'a', 'b') {
    $d = @(Get-ChildItem -LiteralPath $perf -Directory |
        Where-Object { $_.Name -like ("*aa-cadence-r92-{0}" -f $cote) } | Sort-Object Name)[-1]
    if ($null -eq $d) { Ecrie "PAS DE DOSSIER pour le cote $cote"; continue }
    $dossiers[$cote] = $d.FullName
    $s = Get-Content -LiteralPath (Join-Path $d.FullName 'summary.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    Ecrie ("--- cote {0} : {1}" -f $cote, $d.Name)
    Ecrie ("    empreinte={0} sceneId={1} cache {2}->{3} fichiers" -f `
        $s.engineSha256.Substring(0, 16), $s.sceneId, $s.cacheBeforeRun.files, $s.cacheAfterRun.files)
    Ecrie ("    porte : fpsCount={0} firstQualifiedSecond={1} observedMaxDraws={2} passed={3} stopReason={4}" -f `
        $s.fpsCount, $s.gameplayCheck.firstQualifiedSecond, $s.gameplayCheck.observedMaxDraws, `
        $s.gameplayCheck.passed, $s.gameplayCheck.stopReason)
    Ecrie ("    fenetre du titre : {0}" -f $s.window)
    Ecrie ("    environnement : GTA6_LOG={0} drawsmini={1}" -f $s.environment.GTA6_LOG, $s.environment.GTA6_MIN_DRAWS)
    $capt = @(Get-ChildItem -LiteralPath $d.FullName -Filter 'screen-*.png' | Sort-Object Name)
    Ecrie ("    captures : {0} ({1})" -f $capt.Count, (($capt | ForEach-Object { '{0}={1} Kio' -f $_.BaseName, [math]::Round($_.Length / 1KB) }) -join ', '))
}

# 6. Les trois lecteurs, sur les dossiers reellement trouves.
if ($dossiers.ContainsKey('a') -and $dossiers.ContainsKey('b')) {
    Ecrie "=== aa-read.py"
    & python (Join-Path $perf 'aa-read.py') $dossiers['a'] $dossiers['b'] *>> $log
    Ecrie "=== cadence-paire.py (a = cote A, b = cote B ; aucune variable entre les deux)"
    & python (Join-Path $perf 'cadence-paire.py') $dossiers['a'] $dossiers['b'] *>> $log
    Ecrie "=== pair-summary.py"
    & python (Join-Path $perf 'pair-summary.py') $dossiers['a'] $dossiers['b'] 2000 *>> $log
}
Ecrie "R92-TERMINEE $(Get-Date -Format o)"
