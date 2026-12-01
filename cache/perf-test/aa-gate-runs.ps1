# Porte A/A : prechauffage du cache partage, puis deux courses de 200 s du
# MEME binaire diagnostic, MEME graine (copies neuves), MEME scene, cache
# chaud partage, capture exacte RGBA aux MEMES numeros de presentation.
# Verdict rendu par exact-gate.py : PASS exige zero octet different.
param(
    [string]$Engine = '',
    [int]$Seconds = 200,
    [int]$RequireGameplayAfter = 160,
    # Ecarts a l'entree en jeu, pas des ordinaux absolus : le chargement varie
    # de plusieurs minutes, donc l'entree tombe a un numero different d'une
    # course a l'autre. Un [int[]] ici : une variable [string] transformerait la
    # liste en « 10 60 120 180 » et le harness refuserait le typage.
    [int[]]$CaptureOffsets = @(10, 60, 120, 180),
    # Les captures tombent sur une scene EN PAUSE (Echap injecte par
    # GTA6_KEYS_AFTER_ENTRY). Une image de menu du titre mesure 84-88 dessins
    # (course 20261201-013622 : 29,0 fps, 33,4 ms, 84 dessins), donc la regle
    # « la moitie des captures a 2000 dessins et plus » tuerait la pairie pour la
    # seule raison que le monde est arrete — ce qui est voulu ici. La porte garde
    # sa raison d'etre autrement : l'entree doit rester une image en jeu, et aucune
    # capture ne doit tomber sous 20 dessins (la, ce serait un cadre vide).
    [switch]$PausedCaptures,
    # Un cache deja chauffe peut etre rejoue au lieu de repartir d'un
    # prechauffage de 200 s. Le dossier doit exister et contenir le resultat
    # d'une course qualifiee en jeu.
    [string]$BaseCache = '',
    # Variables du moteur appliquees aux DEUX courses (un A/B change une seule
    # de ces valeurs). Transmises telles quelles au harness, qui les grave dans
    # environment/ du summary.json.
    [string[]]$Variables = @()
)

$ErrorActionPreference = 'Stop'
# Un ecart de presentation se lit en secondes d'image, pas en nombre geant :
# le 1er decembre, la liste « 10,40,80,120 » est passee par le shell d'abord
# converti en 104080120 (PowerShell lit la virgule comme separateur de
# milliers), et la course a Echoue sur une capture impossible au lieu de dire
# que son reglage etait faux.
foreach ($offset in @($CaptureOffsets)) {
    if ($offset -lt 0 -or $offset -gt 600) {
        throw "CaptureOffsets irrealistes : $offset (attendu 0 a 600, liste recue = [$(($CaptureOffsets | ForEach-Object { "$_" }) -join ' ')])"
    }
}
if (@($CaptureOffsets).Count -lt 2) {
    throw "CaptureOffsets doit recevoir au moins deux ecarts, regu [$(($CaptureOffsets | ForEach-Object { "$_" }) -join ' ')]"
}
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$seed = Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = if ($BaseCache) {
    if ([System.IO.Path]::IsPathRooted($BaseCache)) { $BaseCache }
    else { Join-Path $root $BaseCache }
    # Un cache reuse vient d'une course qualifiee ; il n'est pas rechauffe.
} else {
    Join-Path $root "cache\perf-test\cache-aa-$stamp"
}
if (-not (Test-Path -LiteralPath $cache)) {
    if (-not $BaseCache) { New-Item -ItemType Directory -Force -Path $cache | Out-Null }
    else { throw "Cache a rejouer absent: $cache" }
}
$sceneId = "aa-$stamp"
# Enter toutes les 200 presentations de 100 a 7000 : la premiere apres
# l'arrivee au menu fait entrer en jeu. Pendant le chargement, les pressions
# ne changent rien (prouve par menu-recon2).
$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })

$harness = Join-Path $PSScriptRoot 'run-direct-diag.ps1'
function Invoke-Run([string]$Label, [string]$DataDir, [string]$CacheDir, [switch]$Capture) {
    $harnessArgs = @{
        Seconds = $Seconds
        Label = $Label
        SceneId = $sceneId
        DataDir = $DataDir
        CacheMode = 'warm'
        CacheDir = $CacheDir
        RequireGameplayAfter = $RequireGameplayAfter
        MinimumDraws = 2000
        # Le menu attend un input ; sans lui la course reste sur l'ecran
        # d'attente pour toujours. Les memes pressions tombent sur les memes
        # presentations dans les deux courses (script par numero d'image),
        # mais elles ne tombent pas au meme moment DU JEU : l'entree en jeu a
        # varie de 580 presentations le 30/11. GTA6_KEYS_STOP_AT_ENTRY coupe la
        # boucle absolue des l'entree detectee, sinon chaque course continue a
        # presser Entree a un point different de sa marche et les scenes divergent.
        KeysFrames = ($EnterPresses -join ',')
        Variables = @($Variables) + @('GTA6_KEYS_STOP_AT_ENTRY=1')
    }
    if ($Capture) {
        $harnessArgs.ExactCapture = $true
        $harnessArgs.RelativeCapture = $true
        $harnessArgs.CaptureFrames = @($CaptureOffsets)
    }
    # Sans ceci, $Engine etait accepte par le script puis jete : le harness
    # jouait son chemin par defaut, qui peut etre un binaire de la veille.
    if ($Engine) {
        $harnessArgs.Engine = if ([System.IO.Path]::IsPathRooted($Engine)) { $Engine }
                              else { Join-Path $root $Engine }
    }
    & $harness @harnessArgs
    if ($LASTEXITCODE -ne 0) { throw "$Label exited with code $LASTEXITCODE" }
    $dir = Get-ChildItem -LiteralPath (Join-Path $root 'cache\perf-test') -Directory -Filter "*-$Label" |
        Sort-Object Name | Select-Object -Last 1
    return $dir.FullName
}

function Copy-Seed([string]$Name) {
    $dest = Join-Path $root "cache\perf-test\saves-$Name-$stamp"
    Copy-Item -LiteralPath $seed -Destination $dest -Recurse
    return $dest
}

Write-Host "SCENE=$sceneId BASE_CACHE=$cache VARIABLES=$($Variables -join ',')"

# 1. Prechauffage en boucle : une course sans capture qui remplit le cache
# partage. Le temps de chargement du titre varie bien plus que le reste
# (46 s a plus de 200 s constates le meme jour) : on reessaie jusqu'a une
# course qui PROUVE l'entree en jeu avant la limite, trois essais au plus.
$qualified = $null
if ($BaseCache) { Write-Host 'PRECHAUFFAGE_REJOU' }
for ($attempt = 1; $attempt -le 3 -and -not $BaseCache -and -not $qualified; $attempt++) {
    try {
        $warmData = Copy-Seed "aa-warmup-$attempt"
        $qualified = Invoke-Run "aa-warmup-$attempt" $warmData $cache
    } catch {
        Write-Host ("WARMUP_ATTEMPT_" + $attempt + "_FAILED: " +
            ($_.Exception.Message -split "`r?`n")[0])
        $qualified = $null
    }
}
if (-not $qualified -and -not $BaseCache) { throw 'aucun prechauffage qualifie en trois essais' }

# 2. Ecarts a l'entree en jeu, pas des ordinaux absolus : le chargement varie
# de plusieurs minutes, donc l'entree tombe a un numero different d'une
# course a l'autre. Le moteur detecte l'entree (draws/image au-dessus du
# seuil) et capture entry+offset ; la porte compare les offsets.
Write-Host ("WARMUP_DIR=" + $qualified)
Write-Host ("CAPTURE_OFFSETS=" + ($CaptureOffsets -join ','))

# 3. Les deux courses A/A, capture exacte relative a l'entree en jeu.
#    Chacune part d'une COPIE du cache chaud : si les deux courses partageaient
#    le meme dossier, la course B demarrerait avec ce que A y a ecrit, donc avec
#    un Etat de depart different. Copy-Item conserve les dates, l'empreinte
#    cache-before-run est donc comparable d'une course a l'autre.
$cacheA = "$cache-a"
$cacheB = "$cache-b"
foreach ($pair in @(@($cache, $cacheA), @($cache, $cacheB))) {
    if (Test-Path -LiteralPath $pair[1]) { Remove-Item -LiteralPath $pair[1] -Recurse -Force }
    Copy-Item -LiteralPath $pair[0] -Destination $pair[1] -Recurse
}
Write-Host ("CACHE_A=" + $cacheA)
Write-Host ("CACHE_B=" + $cacheB)
$dirA = Invoke-Run 'aa-run-a' (Copy-Seed 'aa-a') $cacheA -Capture
$dirB = Invoke-Run 'aa-run-b' (Copy-Seed 'aa-b') $cacheB -Capture

# 4. Verifications par course : entree detectee dans le journal, lectures en
# jeu en nombre suffisant, et draws au-dessus du seuil aux images capturees.
foreach ($dir in @($dirA, $dirB)) {
    $log = Join-Path $dir 'stderr.log'
    # Le journal porte les sequences ANSI de tracing: 'frame' et '=' sont
    # separes par du couleur, donc tout motif qui les colle echoue sur la
    # ligne brute. Les lignes sont nettoyees avant toute lecture.
    $lines = @(Get-Content -LiteralPath $log | ForEach-Object {
        [regex]::Replace($_, '\x1b\[[0-9;]*m', '')
    })
    $frames = @{}
    foreach ($line in $lines) {
        if ($line -match '\| frame (\d+): ([\d.]+) ms, (\d+) draws;') {
            $frames[[int]$Matches[1]] = [int]$Matches[3]
        }
    }
    $entry = $null
    foreach ($line in $lines) {
        if ($line -match 'play entry seen.*frame=(\d+)') { $entry = [int]$Matches[1] }
    }
    if ($null -eq $entry) { throw "entree en jeu jamais detectee dans $dir" }
    $entryDraws = $frames[$entry]
    if ($null -eq $entryDraws -or $entryDraws -lt 2000) {
        throw "l'entree $entry n'est pas une image en jeu dans $dir (draws=$entryDraws)"
    }
    $inPlay = @($frames.Values | Where-Object { $_ -ge 2000 })
    if ($inPlay.Count -lt 20) { throw "seulement $($inPlay.Count) lectures en jeu dans $dir" }
    # Le compte de dessins d'une image n'est pas stable pendant le jeu : la
    # course A de 01:04 du 1er decembre a rendu 7 862, 2 239, 529 puis 7 276
    # dessins a ses quatre captures, le 529 etant un fondu legitime du titre.
    # Exiger 2 000 dessins a CHAQUE capture tuait donc la paire apres avoir paye
    # les deux courses, sans rendre de verdict. La porte garde sa raison d'etre :
    # l'entree doit etre en jeu, la moitie des captures aussi, et aucune capture
    # ne doit tomber sous 200 dessins (la, ce serait un ecran vide, et une porte
    # comparee sur du noir ne prouverait rien).
    $heavy = 0
    # Sur scene en pause, le seuil d'une capture est 20 dessins (un cadre vide),
    # pas 200 : le titre en arret ne rend qu'un menu de 84-88 dessins.
    $floor = if ($PausedCaptures) { 20 } else { 200 }
    foreach ($offset in @($CaptureOffsets)) {
        $n = $entry + [int]$offset
        $draws = $frames[$n]
        if ($null -eq $draws) { throw "frame $n (entree $entry + $offset) absente du journal de $dir" }
        if ($draws -lt $floor) {
            throw "frame $n (entree $entry + $offset) presque vide dans $dir ($draws draws, plancher $floor)"
        }
        if ($draws -ge 2000) { $heavy += 1 }
        Write-Host ("  capture $dir offset=$offset frame=$n draws=$draws")
    }
    if (-not $PausedCaptures -and $heavy * 2 -lt @($CaptureOffsets).Count) {
        throw ("moins de la moitie des captures en jeu dans $dir ($heavy sur " +
            "$(@($CaptureOffsets).Count) a 2000 dessins et plus)")
    }
    Write-Host ("IN_PLAY_CHECK_OK=" + (Split-Path $dir -Leaf) + " entry=$entry")
}

# 4. Porte visuelle zero tolerance.
Write-Host '=== PORTE VISUELLE A/A ==='
python (Join-Path $root 'cache\perf-test\exact-gate.py') $dirA $dirB --engine-must-match
$gateExit = $LASTEXITCODE
Write-Host ("GATE_EXIT=" + $gateExit)
Write-Host "DIR_A=$dirA"
Write-Host "DIR_B=$dirB"
exit $gateExit
