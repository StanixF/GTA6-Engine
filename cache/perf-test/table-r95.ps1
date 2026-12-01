# R95 : lire la table que le chercheur trouve trop courte.
#
# Le titre s'arrete a .text+0x4da6315, la chute de la boucle du chercheur 0x4da62d0. Le rapporteur
# imprime deja registres et pile ; la course de r94 montrait rax = r9 = 2, donc DEUX plages
# seulement, et une cle 0xfedcc18900120015 hors des
# deux. Le corps detruit dit qui tient cette cle : l'appelant 0x47cab51 lit *(conteneur+0x80),
# appelle le chercheur, puis remplace le champ par cle + longueur rendue. C'est un curseur.
#
# Le dump ajoute au rapporteur (feature diagnostics seulement) rend maintenant : la table, ses
# octets d'en-tete, chaque plage {debut, fin, taille}, l'adresse du curseur et les champs
# +0x70 a +0x90 du conteneur. Cette course ne juge rien : elle nomme. Porte ETEINTE, parce que
# c'est l'arret qui produit le dump.
#
# Regles tenues : ce fichier n'est pas edite apres lancement ; aucun .rs ne bouge pendant le cours ;
# le binaire est plus recent que la source et son empreinte est gravee dans summary.json ; une seule
# course active ; les portes de livraison tournent avant, pas pendant.
$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $perf ("r95-table-{0}.out.log" -f $stamp)
Set-Content -LiteralPath $log -Value "=== r95 commence $stamp" -Encoding UTF8
$env:PYTHONIOENCODING = 'utf-8'

function Ecrie($t) { Add-Content -LiteralPath $log -Value $t -Encoding UTF8 }

# 0. Un seul mesureur a la fois, et pas de porte en train de compiler.
$vivants = @(Get-Process -Name 'GTA6' -ErrorAction SilentlyContinue)
if ($vivants.Count -gt 0) { Ecrie 'ARRETE : une course GTA6 tourne deja'; exit 1 }
$portes = @(Get-Process -Name 'cargo','rustc' -ErrorAction SilentlyContinue)
if ($portes.Count -gt 0) { Ecrie 'ARRETE : les portes tournent encore'; exit 1 }

# 1. Le binaire qui porte le dump.
Ecrie "=== build diag start $(Get-Date -Format o)"
$env:RUSTUP_TOOLCHAIN = '1.98.1'
$env:CARGO_TARGET_DIR = Join-Path $root 'sdk\Build\rust-diag'
& cargo build --profile diag --features diagnostics --manifest-path (Join-Path $root 'sdk\Engine\Cargo.toml') -p gta6 *>> $log
Ecrie ("=== cargo sortie {0}" -f $LASTEXITCODE)
if ($LASTEXITCODE -ne 0) { Ecrie 'ARRETE : cargo build rouge'; exit 1 }
$binDir = Join-Path $perf ("bin-r95-{0}" -f $stamp)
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
$cache = Join-Path $perf ("cache-r95-temoin-{0}" -f $stamp)
$data = Join-Path $perf ("saves-r95-temoin-{0}" -f $stamp)
Copy-Item -LiteralPath $source -Destination $cache -Recurse
Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

# 2. Un cours de 300 s, porte ETEINTE : c'est l'arret qui produit le dump.
Ecrie "=== course temoin start $(Get-Date -Format o) (cache $(@(Get-ChildItem -LiteralPath $cache -Recurse -File).Count) fichiers)"
$h = @{
    Seconds              = 300
    Label                = 'table-r95-temoin'
    SceneId              = ("table-r95-temoin-{0}" -f $stamp)
    Engine               = $engine
    DataDir              = $data
    CacheMode            = 'warm'
    CacheDir             = $cache
    RequireGameplayAfter = 180
    MinimumDraws         = 2000
    KeysFrames           = ($presses -join ',')
    CaptureAt            = @(90, 180, 280)
    Variables            = @('GTA6_KEYS_STOP_AT_ENTRY=1')
}
try {
    & (Join-Path $perf 'run-direct-diag.ps1') @h *>> $log
    Ecrie "=== course temoin rendue (sortie $LASTEXITCODE) $(Get-Date -Format o)"
} catch {
    Ecrie ("=== course temoin interrompue : {0}" -f $_.Exception.Message.Split([char]10)[0])
}

# 3. Le dump.
$d = @(Get-ChildItem -LiteralPath $perf -Directory |
    Where-Object { $_.Name -like '*table-r95-temoin' } | Sort-Object Name)[-1]
if ($null -eq $d) { Ecrie 'ARRETE : pas de dossier de course'; exit 1 }
$s = Get-Content -LiteralPath (Join-Path $d.FullName 'summary.json') -Raw -Encoding UTF8 | ConvertFrom-Json
Ecrie "--- $($d.Name) : empreinte=$($s.engineSha256.Substring(0,16)) fpsCount=$($s.fpsCount) maxDraws=$($s.gameplayCheck.observedMaxDraws) passed=$($s.gameplayCheck.passed)"
foreach ($pat in @('search pad: table', '^    \[', 'cursor 0x', '0x80000003', 'unhandled exception')) {
    $m = @(Select-String -LiteralPath (Join-Path $d.FullName 'stderr.log') -Pattern $pat | ForEach-Object { $_.Line })
    Ecrie ("    motif '{0}' : {1} ligne(s)" -f $pat, $m.Count)
    foreach ($one in @($m | Select-Object -First 8)) { Ecrie ("      " + $one.Substring(0, [Math]::Min(190, $one.Length))) }
}
Ecrie "R95-TERMINEE $(Get-Date -Format o)"
