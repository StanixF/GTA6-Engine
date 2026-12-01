# R96 : avoir enfin le dump de la table, meme si le piege ne tombe pas a heure fixe.
#
# R95 a joue exactement le meme cours que le temoin de r94 (meme cache, memes touches, porte
# eteinte) mais 300 s au lieu de 420 s : le titre etait VIVANT a 299,8 s avec 8 757 dessins et
# AUCUNE exception. En relisant les quatorze dossiers de course les plus recents, le piege du
# chercheur apparait dans dix d'entre eux, et quatre cours se sont arretes autrement : deux en
# violation d'acces ailleurs, un sans jamais entrer en jeu, un (r95) survit jusqu'a la fin de sa
# fenetre. « Le titre s'arrete seul vers 244 s » etait donc une regularite de trajectoire, pas une
# horloge : ce qui varie, c'est la cle que le jeu demande, pas le chercheur.
#
# Donc : deux cours de 420 s a la suite, et on s'arrete des que le dump est rendu. Aucun code ne
# bouge pendant la course ; le binaire est plus recent que la source et son empreinte est gravee ;
# une seule course active ; les portes de livraison ont deja tourne vertes sur ce source.
$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $perf ("r96-table-{0}.out.log" -f $stamp)
Set-Content -LiteralPath $log -Value "=== r96 commence $stamp" -Encoding UTF8
$env:PYTHONIOENCODING = 'utf-8'

function Ecrie($t) { Add-Content -LiteralPath $log -Value $t -Encoding UTF8 }

# 0. Un seul mesureur a la fois, et pas de porte en train de compiler.
$vivants = @(Get-Process -Name 'GTA6' -ErrorAction SilentlyContinue)
if ($vivants.Count -gt 0) { Ecrie 'ARRETE : une course GTA6 tourne deja'; exit 1 }
$portes = @(Get-Process -Name 'cargo','rustc' -ErrorAction SilentlyContinue)
if ($portes.Count -gt 0) { Ecrie 'ARRETE : les portes tournent encore'; exit 1 }

# 1. Le binaire qui porte le dump (le meme que r95, verifie par son empreinte).
Ecrie "=== build diag start $(Get-Date -Format o)"
$env:RUSTUP_TOOLCHAIN = '1.98.1'
$env:CARGO_TARGET_DIR = Join-Path $root 'sdk\Build\rust-diag'
& cargo build --profile diag --features diagnostics --manifest-path (Join-Path $root 'sdk\Engine\Cargo.toml') -p gta6 *>> $log
Ecrie ("=== cargo sortie {0}" -f $LASTEXITCODE)
if ($LASTEXITCODE -ne 0) { Ecrie 'ARRETE : cargo build rouge'; exit 1 }
$binDir = Join-Path $perf ("bin-r96-{0}" -f $stamp)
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

function Course($nom, $secondes, $caps) {
    $cache = Join-Path $perf ("cache-r96-{0}-{1}" -f $nom, $stamp)
    $data = Join-Path $perf ("saves-r96-{0}-{1}" -f $nom, $stamp)
    Copy-Item -LiteralPath $source -Destination $cache -Recurse
    Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
    Ecrie "=== course $nom start $(Get-Date -Format o)"
    $h = @{
        Seconds              = $secondes
        Label                = ("table-r96-{0}" -f $nom)
        SceneId              = ("table-r96-{0}-{1}" -f $nom, $stamp)
        Engine               = $engine
        DataDir              = $data
        CacheMode            = 'warm'
        CacheDir             = $cache
        RequireGameplayAfter = 180
        MinimumDraws         = 2000
        KeysFrames           = ($presses -join ',')
        CaptureAt            = $caps
        Variables            = @('GTA6_KEYS_STOP_AT_ENTRY=1')
    }
    try {
        & (Join-Path $perf 'run-direct-diag.ps1') @h *>> $log
        Ecrie "=== course $nom rendue (sortie $LASTEXITCODE) $(Get-Date -Format o)"
    } catch {
        Ecrie ("=== course $nom interrompue : {0}" -f $_.Exception.Message.Split([char]10)[0])
    }
    return @(Get-ChildItem -LiteralPath $perf -Directory |
        Where-Object { $_.Name -like "*table-r96-$nom" } | Sort-Object Name)[-1]
}

# 2. Le dump cherche : la ligne que le rapporteur rend au piege.
function Cherche($dossier) {
    $sortie = @(Select-String -LiteralPath (Join-Path $dossier.FullName 'stderr.log') `
        -Pattern 'search pad: table' | ForEach-Object { $_.Line })
    return $sortie
}

$venues = @()
foreach ($nom in @('une', 'deux')) {
    $d = Course $nom 420 @(90, 200, 320, 400)
    if ($null -eq $d) { Ecrie "ARRETE : pas de dossier pour $nom"; break }
    $s = Get-Content -LiteralPath (Join-Path $d.FullName 'summary.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $g = $s.gameplayCheck
    $piege = @(Select-String -LiteralPath (Join-Path $d.FullName 'stderr.log') -Pattern 'exception 0x80000003').Count
    $av = @(Select-String -LiteralPath (Join-Path $d.FullName 'stderr.log') -Pattern 'exception 0xc0000005').Count
    Ecrie "--- $nom : $($d.Name) empreinte=$($s.engineSha256.Substring(0,16)) arret=$($g.stopReason) maxDraws=$($g.observedMaxDraws) piege=$piege av=$av"
    $dump = @(Cherche $d)
    foreach ($une in $dump) { Ecrie ("    DUMP : " + $une.Trim()) }
    $apres = @(Select-String -LiteralPath (Join-Path $d.FullName 'stderr.log') `
        -Pattern 'search pad: table' -Context 0, 8)
    foreach ($b in $apres) {
        foreach ($l in @($b.Line) + $b.Context.PostContext) { Ecrie ("      " + $l.Trim().Substring(0, [Math]::Min(180, $l.Trim().Length))) }
    }
    $venues += ,$d
    if ($dump.Count -gt 0) { Ecrie "=== dump obtenu des $nom"; break }
}
Ecrie "R96-TERMINEE $(Get-Date -Format o)"
