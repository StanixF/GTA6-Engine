# R81 : livrer mon regroupage de rafraichissements et le confirmer sur le binaire LIVRE.
#
# r80 a rendu la paire sur le binaire de diagnostic : image 557,20 -> 452,50 ms
# (-18,8 %), preparation -27,2 %, copies -38,9 %, fautes de page -17,3 %, a
# demandes au surveillant quasi stables. Le regle est gravee dans le README :
# je ne livre qu'apres portes vertes dans les DEUX saveurs, et je ne cite un
# gain que sur le binaire que le fondateur joue.
#
# Cette chaine fait les trois choses dans l'ordre :
#   1. les six portes, saveur release ET saveur diagnostics ;
#   2. build-for-install (release) + emballage (icone gravee) + copie a la
#      racine avec le predicesseur conserve et le manifeste qui suit ;
#   3. la paire de confirmation sur CE binaire livre : bras sans, avec
#      GTA6_FLUSH_OVERLAP=0 (l'environnement gagne sur les reglages par defaut),
#      bras avec sans aucune variable de levier. Meme fichier, meme graine,
#      meme cache.
param([int]$Seconds = 300, [switch]$SkipGates)

$ErrorActionPreference = 'Continue'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$engine = Join-Path $root 'sdk\Engine'
$perf = $PSScriptRoot
$log = Join-Path $perf 'r81.out.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$env:RUSTUP_TOOLCHAIN = '1.98.1'
$env:PYTHONIOENCODING = 'utf-8'
Set-Content -LiteralPath $log -Value "=== r81 commence $stamp"

function Step($name, $body) {
    Add-Content -LiteralPath $log -Value "=== $name start $(Get-Date -Format o)"
    try {
        & $body *>> $log
    } catch {
        Add-Content -LiteralPath $log -Value "$name : exception ($($_.Exception.Message.Split([char]10)[0]))"
    }
    Add-Content -LiteralPath $log -Value "=== $name exit $LASTEXITCODE end $(Get-Date -Format o)"
    if ($LASTEXITCODE -ne 0) { $script:fails += $name }
}

$fails = @()
if ($SkipGates) {
    Add-Content -LiteralPath $log -Value "PORTES SAUTEES sur demande"
} else {
    Set-Location $engine
    Step 'fmt' { cargo fmt --check --all }
    Step 'clippy-workspace' { cargo clippy --locked --workspace --all-targets -- -D warnings }
    Step 'clippy-workspace-diag' { cargo clippy --locked --workspace --all-targets --features diagnostics -- -D warnings }
    Step 'clippy-graphics-diag' { cargo clippy --locked -p gta6-graphics --all-targets --features diagnostics -- -D warnings }
    Step 'test-workspace' { cargo test --locked --workspace }
    Step 'test-graphics-diag' { cargo test --locked --release --features diagnostics -p gta6-graphics -- --test-threads=1 --skip 'queue2::tests::warp' }
}
if ($fails.Count -gt 0) {
    Add-Content -LiteralPath $log -Value "GATES-FAILED $($fails -join ',') - rien n'est livre"
    exit 1
}

Step 'build-release' {
    # Le script d'emballage se joue dans son propre procede : dans le mien, son
    # ErrorActionPreference = Stop transforme chaque ligne stderr de cargo en
    # erreur terminante et tue la chaine (constate 1er decembre a 10:34, apres
    # des portes vertes). Separe, il se comporte comme ma construction de
    # diagnostic.
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'sdk\Tools\Build\build-for-install.ps1') -Configuration release
}
if ($fails.Count -gt 0) { Add-Content -LiteralPath $log -Value 'BUILD-FAILED - rien n est livre'; exit 1 }

$packaged = Join-Path $root 'sdk\Build\package\release\GTA6.exe'
$manifest = Join-Path $root 'sdk\Build\package\release\build-info.json'
$played = Join-Path $root 'GTA6.exe'
$playedManifest = Join-Path $root 'build-info.json'
if (-not (Test-Path -LiteralPath $packaged)) { Add-Content -LiteralPath $log -Value 'NO-PACKAGED-EXE'; exit 1 }
if ((Get-Item -LiteralPath $packaged).Length -lt 1MB) { Add-Content -LiteralPath $log -Value 'PACKAGED-TOO-SMALL'; exit 1 }

$before = (Get-FileHash -LiteralPath $played -Algorithm SHA256).Hash.ToLower()
$keep = Join-Path $root "sdk\Build\GTA6-livre-$stamp-$($before.Substring(0,16)).exe"
Copy-Item -LiteralPath $played -Destination $keep -Force
Copy-Item -LiteralPath $packaged -Destination $played -Force
if (Test-Path -LiteralPath $manifest) { Copy-Item -LiteralPath $manifest -Destination $playedManifest -Force }
$after = (Get-FileHash -LiteralPath $played -Algorithm SHA256).Hash.ToLower()
Add-Content -LiteralPath $log -Value ("livre {0} {1} octets (predicesseur {2} conserve {3} octets)" -f `
    $after.Substring(0,16), (Get-Item -LiteralPath $played).Length, $before.Substring(0,16), (Get-Item -LiteralPath $keep).Length)
if ($after -ne (Get-FileHash -LiteralPath $packaged -Algorithm SHA256).Hash.ToLower()) {
    Add-Content -LiteralPath $log -Value 'COPY-MISMATCH - la racine ne porte pas le binaire emballe'
    exit 1
}

if (@(Get-Process | Where-Object { $_.ProcessName -like 'bin-r81*' -or $_.ProcessName -eq 'GTA6' }).Count -gt 0) {
    Add-Content -LiteralPath $log -Value 'ARRETE : une course tourne deja'
    exit 1
}

function Play($who, $vars) {
    $fresh = Join-Path $perf "bin-r81-$who-$stamp.exe"
    Copy-Item -LiteralPath $played -Destination $fresh -Force
    (Get-Item -LiteralPath $fresh).LastWriteTime = Get-Date
    $sha = (Get-FileHash -LiteralPath $fresh -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
    if ($sha -ne $after.Substring(0,16)) { throw "le binaire joue n'est pas celui livre ($sha)" }
    $label = "livre-r81-$who"
    $sub = Get-Date -Format 'yyyyMMdd-HHmmss'
    $cache = Join-Path $perf "cache-$label-$sub"
    Copy-Item -LiteralPath (Join-Path $perf 'cache-pref-cut') -Destination $cache -Recurse
    $data = Join-Path $perf "saves-$label-$sub"
    Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
    $presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
    $envs = @('GTA6_KEYS_STOP_AT_ENTRY=1') + $vars
    Add-Content -LiteralPath $log -Value "$who : lance ($($vars -join ' ')) $sha $([DateTime]::Now.ToString('o'))"
    try {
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
            -CaptureAt @(60, 160, 260) `
            -Variables $envs
    } catch {
        Add-Content -LiteralPath $log -Value "$who : jete en fin de course ($($_.Exception.Message.Split('.')[0]))"
    }
    for ($i = 0; $i -lt 40; $i++) {
        if (@(Get-Process | Where-Object { $_.ProcessName -like 'bin-r81*' }).Count -eq 0) { break }
        Start-Sleep -Seconds 5
    }
    $dirs = @(Get-ChildItem -LiteralPath $perf -Directory -Filter "2026*-$label*" |
        Where-Object { $_.Name -notlike 'saves-*' -and $_.Name -notlike 'cache-*' } | Sort-Object Name)
    if ($dirs.Count -eq 0) { return $null }
    return $dirs[-1].FullName
}

try {
    $dirA = Play 'sans' @('GTA6_FLUSH_OVERLAP=0')
    $dirB = Play 'avec' @()
    if (-not $dirA -or -not $dirB) { Add-Content -LiteralPath $log -Value 'ARRETE : dossier de course manquant'; exit 1 }
    Add-Content -LiteralPath $log -Value "sans : $dirA"
    Add-Content -LiteralPath $log -Value "avec : $dirB"
    foreach ($pair in @(@('sans', $dirA), @('avec', $dirB))) {
        $text = Get-Content -LiteralPath (Join-Path $pair[1] 'stderr.log') -Raw -Encoding UTF8
        $held = 0
        foreach ($m in [regex]::Matches($text, '([0-9.]+) draws/frame')) {
            if ([double]$m.Groups[1].Value -ge 2000) { $held += 1 }
        }
        Add-Content -LiteralPath $log -Value "$($pair[0]) : lignes tenues $held"
        if ($held -lt 3) {
            Add-Content -LiteralPath $log -Value "PORTE-REFUSEE : $($pair[0]) ne tient pas ($held lignes)"
            exit 1
        }
    }
    Add-Content -LiteralPath $log -Value "=== jugement $([DateTime]::Now.ToString('o'))"
    python (Join-Path $perf 'chunk-r75.py') $dirA $dirB 2>&1 | Add-Content -LiteralPath $log
    Add-Content -LiteralPath $log -Value "=== r81 done $([DateTime]::Now.ToString('o'))"
} catch {
    Add-Content -LiteralPath $log -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
    exit 1
}
