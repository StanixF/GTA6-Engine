# R94 : le piege que je viens de nommer est-il bien mon mur de 280 s ?
#
# Ce que la lecture du titre a rendu (note cadeau-ghidra-le-mur-nomme-1er-decembre.md) :
#   - chaque cours meurt sur 0x80000003 a .text+0x4da6315, un int3 atteint par CHUTE de la
#     boucle de recherche qui le precede (cmp rax,r9 / jne en arriere, puis int3, xor eax,eax,
#     ret). Derriere, la fonction renvoie 0 ; le premier appelant ajoute ce 0 a un pointeur.
#   - sur les 99 875 174 octets de .text : 17 pieges de cette forme, 2 seulement atteints par
#     chute de boucle (0x4da6315 et 0x19f79c8).
#   - ma porte GTA6_POOL_NO_ASSERT suit les sauts dont la CIBLE est un piege : elle ne peut
#     pas voir celui-ci. Les deux jeux sont disjoints par forme (test `the_pool_scan_cannot_see...`).
#
# Ce que joue r94 : MEME binaire (celui qui porte la porte), deux cours de 420 s, porte ETEINTE
# puis porte ALLUMEE. Le temoin ferme deux questions a la fois : est-ce que le nouveau binaire
# meurt toujours vers 280 s, et est-ce que sa cadence tient celle de r93. Un preflight court
# precede la paire : il doit rendre la ligne " search-failure int3s now return null " avec ses
# RVA graves, sinon la paire ne prouverait rien.
#
# Regles tenues : ce fichier n'est pas edite apres lancement ; aucun .rs ne bouge pendant les
# cours ; le binaire est plus recent que la source et son empreinte est gravee dans chaque
# summary.json ; les cours partent de COPIES du meme cache (celui de r92 cote A, 4 690 pieces) ;
# une seule course active.
$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $perf ("r94-notfound-{0}.out.log" -f $stamp)
Set-Content -LiteralPath $log -Value "=== r94 commence $stamp" -Encoding UTF8
$env:PYTHONIOENCODING = 'utf-8'

function Ecrie($t) { Add-Content -LiteralPath $log -Value $t -Encoding UTF8 }

# 0. Un seul mesureur a la fois.
$vivants = @(Get-Process -Name 'GTA6' -ErrorAction SilentlyContinue)
if ($vivants.Count -gt 0) { Ecrie 'ARRETE : une course GTA6 tourne deja'; exit 1 }

# 1. Le binaire qui porte la porte.
Ecrie "=== build diag start $(Get-Date -Format o)"
$env:RUSTUP_TOOLCHAIN = '1.98.1'
$env:CARGO_TARGET_DIR = Join-Path $root 'sdk\Build\rust-diag'
& cargo build --profile diag --features diagnostics --manifest-path (Join-Path $root 'sdk\Engine\Cargo.toml') -p gta6 *>> $log
Ecrie ("=== cargo sortie {0}" -f $LASTEXITCODE)
if ($LASTEXITCODE -ne 0) { Ecrie 'ARRETE : cargo build rouge'; exit 1 }
$binDir = Join-Path $perf ("bin-r94-{0}" -f $stamp)
New-Item -ItemType Directory -Path $binDir | Out-Null
Copy-Item -LiteralPath (Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.exe') -Destination (Join-Path $binDir 'GTA6.exe')
$engine = Join-Path $binDir 'GTA6.exe'
$jeune = @(Get-ChildItem -LiteralPath (Join-Path $root 'sdk\Engine') -Recurse -Filter '*.rs' |
    Where-Object { $_.LastWriteTime -gt (Get-Item -LiteralPath $engine).LastWriteTime })
$sha = (Get-FileHash -LiteralPath $engine -Algorithm SHA256).Hash.Substring(0, 16)
Ecrie ("binaire : {0} ({1} octets), {2} source(s) plus recente(s)" -f $sha, (Get-Item -LiteralPath $engine).Length, $jeune.Count)
if ($jeune.Count -gt 0) { Ecrie 'ARRETE : le binaire date davant la source'; exit 1 }

$presses = @(for ($n = 100; $n -le 9000; $n += 200) { "$n`:Enter" })
$source = Join-Path $perf 'cache-r92-a-20261201-140743'
if (-not (Test-Path -LiteralPath $source)) { Ecrie 'ARRETE : pas de cache r92-a a copier'; exit 1 }

function Course($nom, $vars, $secondes, $apres, $caps) {
    $cache = Join-Path $perf ("cache-r94-{0}-{1}" -f $nom, $stamp)
    $data = Join-Path $perf ("saves-r94-{0}-{1}" -f $nom, $stamp)
    Copy-Item -LiteralPath $source -Destination $cache -Recurse
    Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
    Ecrie ("=== course $nom start $(Get-Date -Format o) (cache {0} fichiers)" -f @(Get-ChildItem -LiteralPath $cache -Recurse -File).Count)
    $h = @{
        Seconds              = $secondes
        Label                = ("notfound-r94-{0}" -f $nom)
        SceneId              = ("notfound-r94-{0}-{1}" -f $nom, $stamp)
        Engine               = $engine
        DataDir              = $data
        CacheMode            = 'warm'
        CacheDir             = $cache
        RequireGameplayAfter = $apres
        MinimumDraws         = 2000
        KeysFrames           = ($presses -join ',')
        CaptureAt            = $caps
        Variables            = $vars
    }
    try {
        & (Join-Path $perf 'run-direct-diag.ps1') @h *>> $log
        Ecrie "=== course $nom rendue (sortie $LASTEXITCODE) $(Get-Date -Format o)"
    } catch {
        Ecrie ("=== course $nom interrompue : {0}" -f $_.Exception.Message.Split([char]10)[0])
    }
}

# 2. Preflight : 45 s, seulement pour la ligne de la porte.
Course 'preflight' @('GTA6_KEYS_STOP_AT_ENTRY=1', 'GTA6_NOTFOUND_NOP=1') 60 45 @(20, 45)
$pf = @(Get-ChildItem -LiteralPath $perf -Directory |
    Where-Object { $_.Name -like '*notfound-r94-preflight' } | Sort-Object Name)[-1]
$ligne = @()
if ($pf) {
    $ligne = @(Select-String -LiteralPath (Join-Path $pf.FullName 'stderr.log') -Pattern 'search-failure int3s' |
        ForEach-Object { $_.Line })
}
Ecrie ("preflight dossier {0} : {1}" -f $(if ($pf) { $pf.Name } else { 'ABSENT' }),
    $(if ($ligne.Count) { $ligne[0] } else { 'AUCUNE LIGNE DE PORTE' }))
if ($ligne.Count -eq 0) {
    Ecrie 'ARRETE : la porte ne rend pas sa ligne'
    if ($pf -and (Test-Path -LiteralPath (Join-Path $pf.FullName 'stderr.log'))) {
        $amorce = @(Get-Content -LiteralPath (Join-Path $pf.FullName 'stderr.log') -TotalCount 40)
        foreach ($a in $amorce) { if ($a -match 'NOP|notfound|int3|error|panic') { Ecrie ("    amorce : " + $a.Substring(0, [Math]::Min(190, $a.Length))) } }
    } else { Ecrie "    pas de stderr.log : la course n a meme pas demarre" }
    exit 1
}

# 3. La paire : temoin (porte eteinte) puis test (porte allumee).
Course 'temoin' @('GTA6_KEYS_STOP_AT_ENTRY=1') 420 200 @(90, 200, 320)
Course 'avec'   @('GTA6_KEYS_STOP_AT_ENTRY=1', 'GTA6_NOTFOUND_NOP=1') 420 200 @(90, 200, 320)

# 4. Relecture : vie, arret, exceptions.
foreach ($nom in @('temoin', 'avec')) {
    $d = @(Get-ChildItem -LiteralPath $perf -Directory |
        Where-Object { $_.Name -like ("*notfound-r94-{0}" -f $nom) } | Sort-Object Name)[-1]
    if ($null -eq $d) { Ecrie "PAS DE DOSSIER pour $nom"; continue }
    $s = Get-Content -LiteralPath (Join-Path $d.FullName 'summary.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    Ecrie ("--- {0} : {1}" -f $nom, $d.Name)
    Ecrie ("    empreinte={0} fpsCount={1} firstQualified={2} maxDraws={3} passed={4} stopReason={5}" -f `
        $s.engineSha256.Substring(0, 16), $s.fpsCount, $s.gameplayCheck.firstQualifiedSecond,
    $s.gameplayCheck.observedMaxDraws, $s.gameplayCheck.passed, $s.gameplayCheck.stopReason)
    foreach ($pat in @('search-failure int3s', 'play entry seen', 'unhandled exception', '0x80000003', 'breakpoint')) {
        $m = @(Select-String -LiteralPath (Join-Path $d.FullName 'stderr.log') -Pattern $pat | ForEach-Object { $_.Line })
        Ecrie ("    motif '{0}' : {1} ligne(s)" -f $pat, $m.Count)
        if ($m.Count -gt 0) { Ecrie ("      " + $m[0].Substring(0, [Math]::Min(190, $m[0].Length))) }
    }
}
Ecrie "R94-TERMINEE $(Get-Date -Format o)"
