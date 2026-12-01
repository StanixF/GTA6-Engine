# R79 : ce que coute reellement mon diviseur de rendu - les chiffres ET les images.
#
# Le 29 novembre, juge sur le binaire joue : GTA6_RT_SCALE 1 -> 2 -> 4 rendait
# 310,8 -> 239,4 -> 230,0 ms d'image (carte 88,8 -> 67,3 -> 42,7 ms) mais coutait, a l'oeil,
# un "grillage fin et meches". La perte est visuelle, pas numerique : c'est donc une
# decision du fondateur, pas la mienne. Ce qui lui a manque pour trancher en un coup
# d'oeil, c'est LA MEME image aux deux reglages, sur le binaire qui porte aujourd'hui
# mes gains (optimisation globale a l'edition de liens).
#
# Cette marche rend deux courses de 300 s sur le MEME binaire de diagnostic, meme
# graine, meme cache, seule GTA6_RT_SCALE change, avec captures exactes des deux cotes.
# Le diviseur ne peut pas etre juge en intra-course : il change la taille de mes cibles
# des l'entree en jeu, donc il n'existe qu'en deux procedes.
#
# portes : au moins trois lignes tenues (dessins > 2 000) de chaque cote, et une capture
# exacte de chaque cote. Sinon j'arrete sans chiffre.
param(
    [int]$Seconds = 300,
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$log = Join-Path $perf 'r79.out.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$out = Join-Path $perf 'r79-qualite'
$env:RUSTUP_TOOLCHAIN = '1.98.1'
$env:PYTHONIOENCODING = 'utf-8'

function Build-Diag {
    # Profil diag separe pour ne pas evincer ma construction de livraison, et
    # merge dans un processus enfant : sous ErrorActionPreference = Stop, une
    # ligne stderr de cargo devient ici une erreur terminante (lecon r78).
    $env:CARGO_TARGET_DIR = Join-Path $root 'sdk\Build\rust-diag'
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & powershell -NoProfile -ExecutionPolicy Bypass -Command `
            "Set-Location '$(Join-Path $root 'sdk\Engine')'; cargo build --locked --profile diag --features diagnostics --manifest-path '$(Join-Path $root 'sdk\Engine\Cargo.toml')' -p gta6 *>&1 | Out-File -Encoding utf8 '$(Join-Path $perf "r79-build-$stamp.log")'; exit `$LASTEXITCODE"
    } finally {
        $ErrorActionPreference = $previous
    }
    $code = $LASTEXITCODE
    Add-Content -LiteralPath $log -Value "diag : build rendu $code $([DateTime]::Now.ToString('o'))"
    if ($code -ne 0) { throw "diag : cargo a rendu $code" }
    Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
}

function Play($exe, $who, $scale) {
    $fresh = Join-Path $perf "bin-r79-$who-$stamp.exe"
    Copy-Item -LiteralPath $exe -Destination $fresh -Force
    (Get-Item -LiteralPath $fresh).LastWriteTime = Get-Date   # garde d'age de mon harnais
    $label = "diviseur-r79-$who"
    $sub = Get-Date -Format 'yyyyMMdd-HHmmss'
    $cache = Join-Path $perf "cache-$label-$sub"
    Copy-Item -LiteralPath (Join-Path $perf 'cache-pref-cut') -Destination $cache -Recurse
    $data = Join-Path $perf "saves-$label-$sub"
    Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
    $presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
    Add-Content -LiteralPath $log -Value "$who : lance (RT_SCALE=$scale) $fresh $((Get-Item -LiteralPath $fresh).Length) octets $([DateTime]::Now.ToString('o'))"
    & (Join-Path $perf 'run-direct-diag.ps1') `
        -Seconds $Seconds `
        -Label $label `
        -SceneId "$label-$sub" `
        -Engine $fresh `
        -DataDir $data `
        -CacheMode 'warm' `
        -CacheDir $cache `
        -RequireGameplayAfter ([Math]::Min(120, $Seconds - 30)) `
        -MinimumDraws 2000 `
        -KeysFrames ($presses -join ',') `
        -ExactCapture `
        -RelativeCapture `
        -CaptureFrames @(60, 160, 260) `
        -Variables @('GTA6_KEYS_STOP_AT_ENTRY=1', "GTA6_RT_SCALE=$scale")
    $dirs = @(Get-ChildItem -LiteralPath $perf -Directory -Filter "2026*-$label*" | Sort-Object Name)
    if ($dirs.Count -eq 0) { return $null }
    return $dirs[-1].FullName
}

try {
    Add-Content -LiteralPath $log -Value "=== r79 commence $stamp (seconds $Seconds)"
    if (@(Get-Process -Name 'GTA6' -ErrorAction SilentlyContinue).Count -gt 0) {
        Add-Content -LiteralPath $log -Value "ARRETE : un GTA6 tourne deja, une seule mesure a la fois"
        exit 1
    }
    $diag = Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.exe'
    if (-not $SkipBuild) { Build-Diag }
    if (-not (Test-Path -LiteralPath $diag)) { Add-Content -LiteralPath $log -Value "ARRETE : pas de binaire de diagnostic a $diag"; exit 1 }
    Add-Content -LiteralPath $log -Value ("diag : {0} ({1} octets)" -f `
        (Get-FileHash -LiteralPath $diag -Algorithm SHA256).Hash.Substring(0, 16).ToLower(), (Get-Item -LiteralPath $diag).Length)
    $dirA = Play $diag 'un' 1
    $dirB = Play $diag 'deux' 2
    if (-not $dirA -or -not $dirB) { Add-Content -LiteralPath $log -Value "ARRETE : dossier de course manquant"; exit 1 }
    Add-Content -LiteralPath $log -Value "un   : $dirA"
    Add-Content -LiteralPath $log -Value "deux : $dirB"

    # Porte de tenue : trois lignes > 2 000 dessins de chaque cote.
    foreach ($pair in @(@('un', $dirA), @('deux', $dirB))) {
        $text = Get-Content -LiteralPath (Join-Path $pair[1] 'stderr.log') -Raw -Encoding UTF8
        $held = 0
        foreach ($m in [regex]::Matches($text, '([0-9.]+) draws/frame')) {
            if ([double]$m.Groups[1].Value -ge 2000) { $held += 1 }
        }
        $shots = @(Get-ChildItem -LiteralPath $pair[1] -Recurse -Filter '*.png' -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match 'exact-capture' })
        Add-Content -LiteralPath $log -Value "$($pair[0]) : lignes tenues $held, captures exactes $($shots.Count)"
        if ($held -lt 3 -or $shots.Count -lt 1) {
            Add-Content -LiteralPath $log -Value "PORTE-REFUSEE : $($pair[0]) ne tient pas (tenues $held, captures $($shots.Count))"
            exit 1
        }
        if (-not (Test-Path -LiteralPath $out)) { New-Item -ItemType Directory -Path $out | Out-Null }
        foreach ($s in $shots) {
            Copy-Item -LiteralPath $s.FullName -Destination (Join-Path $out "$($pair[0])-$($s.Name)") -Force
            Add-Content -LiteralPath $log -Value ("image {0}-{1} : {2} octets {3}" -f $pair[0], $s.Name, $s.Length,
                (Get-FileHash -LiteralPath $s.FullName -Algorithm SHA256).Hash.Substring(0, 16).ToLower())
        }
    }
    Add-Content -LiteralPath $log -Value "=== jugement $([DateTime]::Now.ToString('o'))"
    python (Join-Path $perf 'chunk-r75.py') $dirA $dirB 2>&1 | Add-Content -LiteralPath $log
    Add-Content -LiteralPath $log -Value "=== r79 done $([DateTime]::Now.ToString('o'))"
} catch {
    Add-Content -LiteralPath $log -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
    exit 1
}
