# R93 : le prix du hasard, cette fois jusqu'au bout (trois cours A-B-A).
#
# Ce que r92 a rendu le 1er decembre (deux cours, memes octets, meme cache, aucune
# variable entre eux) :
#   - MA PORTE DE CADENCE N'EST PAS LE PROBLEME. Avec le filtre par defaut ('info'),
#     elle a lu 40 lignes cote A et 21 cote B. r90 et r91 lisaient 0 ligne parce que
#     JEUR passes GTA6_LOG=2 : dans r91 (GTA6_LOG=2) le journal ne porte que 2 lignes
#     de cadence, dans r92 (info) il en porte 263 et 59. Le faux positif etait ma
#     propre variable, pas le titre.
#   - LE VRAI PROBLEME EST L'ENTREE. Le cote A est entre en jeu a l'image 1 597,
#     ~118 s apres son depart ; le cote B a l'image 2 233, ~159 s apres son depart.
#     Quarante et une secondes d'ecart entre deux cours identiques. Ma porte etait a
#     120 s : elle tombait pile dans cet ecart, donc B a ete coupe alors qu'il entrait.
#   - CONSEQUENCE : appariement « en jeu calme » impossible sur cette paire (0 paire),
#     donc je n'ai toujours pas le chiffre que je cherche : l'ecart de cadence entre
#     deux cours SANS variable.
#
# Ce que joue r93 : TROIS cours du MEME binaire, dans l'ordre A-B-A, avec 420 s chacun
# et une porte d'entree a 200 s (au lieu de 120) pour qu'aucun cote ne meure a la
# porte. Le deuxieme A ferme la question de la position : si mes deux A s'ecartent
# autant que A de B, ce n'etait pas la variable, c'etait l'ordre.
#
# Regles tenues : ce fichier n'est pas edite apres son lancement ; aucun .rs ne bouge
# pendant les cours ; le binaire est verifie plus recent que la source et son empreinte
# est gravee dans les trois summary.json ; les trois cours partent de TROIS COPIES du
# meme cache (le plus sature que j'aie, laisse par r92 cote A) ; une seule course active.
$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $perf ("r93-aa-{0}.out.log" -f $stamp)
Set-Content -LiteralPath $log -Value "=== r93 commence $stamp"
$env:PYTHONIOENCODING = 'utf-8'

function Ecrie($t) { Add-Content -LiteralPath $log -Value $t }

# 0. Un seul mesureur a la fois.
$vivants = @(Get-Process -Name 'GTA6' -ErrorAction SilentlyContinue)
if ($vivants.Count -gt 0) { Ecrie 'ARRETE : une course GTA6 tourne deja'; exit 1 }

# 1. Le binaire de r92, si la source n'a pas bouge depuis ; sinon je le rebatis.
$engine = Join-Path $perf ("bin-r92-a-{0}\GTA6.exe" -f '20261201-140743')
if (-not (Test-Path -LiteralPath $engine)) {
    Ecrie "=== build diag start $(Get-Date -Format o)"
    $env:RUSTUP_TOOLCHAIN = '1.98.1'
    $env:CARGO_TARGET_DIR = Join-Path $root 'sdk\Build\rust-diag'
    & cargo build --profile diag --features diagnostics --manifest-path (Join-Path $root 'sdk\Engine\Cargo.toml') -p gta6 *>> $log
    Ecrie ("=== cargo sortie {0}" -f $LASTEXITCODE)
    if ($LASTEXITCODE -ne 0) { Ecrie 'ARRETE : cargo build rouge'; exit 1 }
    $engine = Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.exe'
}
$jeune = @(Get-ChildItem -LiteralPath (Join-Path $root 'sdk\Engine') -Recurse -Filter '*.rs' |
    Where-Object { $_.LastWriteTime -gt (Get-Item -LiteralPath $engine).LastWriteTime })
$sha = (Get-FileHash -LiteralPath $engine -Algorithm SHA256).Hash.Substring(0, 16)
Ecrie ("binaire : {0} ({1} octets), {2} source(s) plus recente(s)" -f $sha, (Get-Item -LiteralPath $engine).Length, $jeune.Count)
if ($jeune.Count -gt 0) { Ecrie 'ARRETE : le binaire date davant la source'; exit 1 }

# 2. Trois caches jumeaux : la MEMME source, copiee trois fois.
$source = Join-Path $perf 'cache-r92-a-20261201-140743'
if (-not (Test-Path -LiteralPath $source)) { Ecrie 'ARRETE : pas de cache r92-a a tripler'; exit 1 }
Ecrie ("cache de depart : {0} fichiers" -f @(Get-ChildItem -LiteralPath $source -Recurse -File).Count)
$presses = @(for ($n = 100; $n -le 9000; $n += 200) { "$n`:Enter" })

# 3. Les trois cours, en sequence : A, B, A.
$cotes = @('1-A', '2-B', '3-A')
$dossiers = @()
foreach ($cote in $cotes) {
    $cache = Join-Path $perf ("cache-r93-{0}-{1}" -f $cote, $stamp)
    $data = Join-Path $perf ("saves-r93-{0}-{1}" -f $cote, $stamp)
    Copy-Item -LiteralPath $source -Destination $cache -Recurse
    Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
    Ecrie ("=== course $cote start $(Get-Date -Format o) (cache {0} fichiers)" -f @(Get-ChildItem -LiteralPath $cache -Recurse -File).Count)
    $harnais = @{
        Seconds              = 420
        Label                = ("aa-trois-r93-{0}" -f $cote)
        SceneId              = ("aa-trois-r93-{0}-{1}" -f $cote, $stamp)
        Engine               = $engine
        DataDir              = $data
        CacheMode            = 'warm'
        CacheDir             = $cache
        RequireGameplayAfter = 200
        MinimumDraws         = 2000
        KeysFrames           = ($presses -join ',')
        CaptureAt            = @(90, 200, 320)
        Variables            = @('GTA6_KEYS_STOP_AT_ENTRY=1')
    }
    try {
        & (Join-Path $perf 'run-direct-diag.ps1') @harnais *>> $log
        Ecrie "=== course $cote rendue (sortie $LASTEXITCODE) $(Get-Date -Format o)"
    } catch {
        Ecrie ("=== course $cote interrompue : {0}" -f $_.Exception.Message.Split([char]10)[0])
    }
}

# 4. Relecture : entree, porte, fenetre, puis le lecteur de phase sur les trois.
foreach ($cote in $cotes) {
    $d = @(Get-ChildItem -LiteralPath $perf -Directory |
        Where-Object { $_.Name -like ("*aa-trois-r93-{0}" -f $cote) } | Sort-Object Name)[-1]
    if ($null -eq $d) { Ecrie "PAS DE DOSSIER pour $cote"; continue }
    $dossiers += $d.FullName
    $s = Get-Content -LiteralPath (Join-Path $d.FullName 'summary.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $entree = @(Select-String -LiteralPath (Join-Path $d.FullName 'stderr.log') -Pattern 'play entry seen' |
        ForEach-Object { $_.Line })
    Ecrie ("--- {0} : {1}" -f $cote, $d.Name)
    Ecrie ("    empreinte={0} cache {1}->{2} fichiers" -f $s.engineSha256.Substring(0, 16), $s.cacheBeforeRun.files, $s.cacheAfterRun.files)
    Ecrie ("    porte : fpsCount={0} firstQualifiedSecond={1} observedMaxDraws={2} passed={3} stopReason={4}" -f `
        $s.fpsCount, $s.gameplayCheck.firstQualifiedSecond, $s.gameplayCheck.observedMaxDraws, $s.gameplayCheck.passed, $s.gameplayCheck.stopReason)
    Ecrie ("    fenetre du titre : {0}" -f $s.window)
    if ($entree.Count -gt 0) { Ecrie ("    entree : {0}" -f ($entree[0] -replace '^.*play entry seen; ', '')) }
}
if ($dossiers.Count -ge 1) {
    foreach ($d in $dossiers) {
        Ecrie ("=== phase-paire.py (un seul cote) {0}" -f (Split-Path $d -Leaf))
        & python (Join-Path $perf 'phase-paire.py') $d 2000 *>> $log
    }
}
if ($dossiers.Count -ge 2) {
    foreach ($paire in @(@(0, 1), @(1, 2), @(0, 2))) {
        Ecrie ("=== phase-paire.py paire {0} contre {1}" -f $cotes[$paire[0]], $cotes[$paire[1]])
        & python (Join-Path $perf 'phase-paire.py') $dossiers[$paire[0]] $dossiers[$paire[1]] 2000 5 *>> $log
    }
}
Ecrie "R93-TERMINEE $(Get-Date -Format o)"
