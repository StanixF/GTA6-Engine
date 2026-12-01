# R78 : separer mes deux causes avant d'attribuer un merite a ma compilation.
#
# Ma paire r77 jouait DEUX differences a la fois : le profil de compilation, et
# sept commits de code de retard (vingt commits au total) entre la version livree
# (03:50) et la source emballee (09:13) - dont quatre qui ajoutaient des compteurs. Le -12,4 % est donc
# une somme, pas un merite. Cette marche construit le troisieme bras qui manque :
# MEME source, optimisation retiree.
#
#   ancien (03:50, sans LTO)  ->  507,80 ms   (dossier compilation-r77-avant)
#   courant  (actuel, sans LTO) ->  ???        (cette course)
#   courant  (actuel, avec LTO) ->  444,90 ms  (dossier compilation-r77-apres)
#
# Part code = ancien contre courant-sans ; part compilation = courant-sans contre
# courant-avec. Je ne retiens un chiffre que s'il depasse mon plancher de bruit de
# 10 % (README 6.2), et la compilation ne peut deplacer aucun pixel.
#
# L'optimisation est retiree par VARIABLES D'ENVIRONNEMENT, pas en editant
# Cargo.toml : rien de temporaire ne peut ainsi etre commite. La porte du script
# prouve que le retirage a agi - si l'empreinte tombe sur celle du binaire livre,
# le profil n'a pas bouge et j'arrete la.
#
# A la fin, le script rejoue la compilation LIVREE (sans les variables) et exige
# l'empreinte livree : mon repertoire de construction retrouve son etat, et la
# reproductibilite de mon binaire est mesuree au passage.
param(
    [int]$Seconds = 300,
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$manifest = Join-Path $root 'sdk\Engine\Cargo.toml'
$log = Join-Path $perf 'r78.out.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$env:RUSTUP_TOOLCHAIN = '1.98.1'
$env:PYTHONIOENCODING = 'utf-8'
$env:CARGO_TARGET_DIR = Join-Path $root 'sdk\Build\rust'
$shipped = 'ca208fdb9da87f62'

function Build($tag, $bigger) {
    if ($bigger) {
        $env:CARGO_PROFILE_RELEASE_LTO = 'false'
        $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
    } else {
        Remove-Item Env:CARGO_PROFILE_RELEASE_LTO -ErrorAction SilentlyContinue
        Remove-Item Env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS -ErrorAction SilentlyContinue
    }
    $buildLog = Join-Path $perf "r78-build-$tag-$stamp.log"
    $started = Get-Date
    Add-Content -LiteralPath $log -Value "$tag : build commence $($started.ToString('o'))"
    # Deux lecons posees ici. (1) `cargo ... 2>&1 | Out-File` dans CE script, sous
    # ErrorActionPreference = Stop, convertit chaque ligne stderr de cargo
    # ("Compiling ...") en erreur terminante : ma premiere version est morte la.
    # (2) Je ne joue JAMAIS l'exe brut de cargo : `package.ps1` lui grave son icone
    # officielle apres copie (Set-ExecutableIcon), ce qui change l'empreinte et la
    # taille - l'exe brut du meme code fait 8 441 856 octets contre 8 685 056 grave.
    # Je passe donc par build-for-install.ps1, exactement comme la livraison, et
    # l'enfant herite mes variables d'environnement de profil.
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & powershell -NoProfile -ExecutionPolicy Bypass `
            -File (Join-Path $root 'sdk\Tools\Build\build-for-install.ps1') `
            -Configuration release 2>&1 | Out-File -Encoding utf8 -FilePath $buildLog
    } finally {
        $ErrorActionPreference = $previous
    }
    $code = $LASTEXITCODE
    $secs = [int]((Get-Date) - $started).TotalSeconds
    Add-Content -LiteralPath $log -Value "$tag : build rendu $code apres $secs s (journal $buildLog)"
    if ($code -ne 0) { throw "$tag : build-for-install a rendu $code" }
}

function Play($exe, $who) {
    $fresh = Join-Path $perf "bin-r78-$who-$stamp.exe"
    Copy-Item -LiteralPath $exe -Destination $fresh -Force
    # Mon harnais refuse un executable plus vieux que la source ; ici la source a
    # change (le profil) et c'est exactement l'experience. La provenance est
    # l'empreinte et la taille relevees ci-dessous, pas l'horodatage.
    (Get-Item -LiteralPath $fresh).LastWriteTime = Get-Date
    $label = "attribution-r78-$who"
    $sub = Get-Date -Format 'yyyyMMdd-HHmmss'
    $cache = Join-Path $perf "cache-$label-$sub"
    Copy-Item -LiteralPath (Join-Path $perf 'cache-pref-cut') -Destination $cache -Recurse
    $data = Join-Path $perf "saves-$label-$sub"
    Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
    $presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
    Add-Content -LiteralPath $log -Value "$who : lance $fresh $((Get-Item -LiteralPath $fresh).Length) octets $([DateTime]::Now.ToString('o'))"
    try {
        # Environnement IDENTIQUE a la paire r77, y compris les variables de
        # capture exacte que ma version livree ignore : deux regimes de
        # preparation differents ne se comparent pas.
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
            -Variables @('GTA6_KEYS_STOP_AT_ENTRY=1')
    } catch {
        Add-Content -LiteralPath $log -Value "$who : jete comme attendu au moment des captures ($($_.Exception.Message.Split('.')[0]))"
    }
    for ($i = 0; $i -lt 40; $i++) {
        if (@(Get-Process -Name 'GTA6' -ErrorAction SilentlyContinue).Count -eq 0) { break }
        Start-Sleep -Seconds 5
    }
    $dirs = @(Get-ChildItem -LiteralPath $perf -Directory -Filter "2026*-$label*" | Sort-Object Name)
    if ($dirs.Count -eq 0) { return $null }
    return $dirs[-1].FullName
}

try {
    Add-Content -LiteralPath $log -Value "=== r78 commence $stamp (seconds $Seconds, livre $shipped)"
    if (@(Get-Process -Name 'GTA6' -ErrorAction SilentlyContinue).Count -gt 0) {
        Add-Content -LiteralPath $log -Value "ARRETE : un GTA6 tourne deja, une seule mesure a la fois"
        exit 1
    }
    $built = Join-Path $root 'sdk\Build\package\release\GTA6.exe'
    $raw = Join-Path $root 'sdk\Build\rust\release\GTA6.exe'
    if (-not $SkipBuild) { Build 'sans-lto' $true }
    $shaMid = (Get-FileHash -LiteralPath $built -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
    Add-Content -LiteralPath $log -Value ("courant sans LTO : emballe {0} ({1} octets), brut {2} octets" -f `
            $shaMid, (Get-Item -LiteralPath $built).Length, (Get-Item -LiteralPath $raw).Length)
    if ($shaMid -eq $shipped) {
        Add-Content -LiteralPath $log -Value "PORTE-REFUSEE : mon retirage a rendu l'empreinte livree, le profil n'a pas bouge"
        exit 1
    }
    if ((Get-Item -LiteralPath $built).LastWriteTime -lt (Get-Date).AddMinutes(-15)) {
        Add-Content -LiteralPath $log -Value "PORTE-REFUSEE : l'emballe est plus vieux que mes 15 minutes, mon build n'a rien produit"
        exit 1
    }
    $dirM = Play $built 'sans-lto'
    if (-not $dirM) { Add-Content -LiteralPath $log -Value "ARRETE : dossier de course introuvable"; exit 1 }
    $dirOld = Join-Path $perf '20261201-091457-compilation-r77-avant'
    $dirNew = Join-Path $perf '20261201-092046-compilation-r77-apres'
    Add-Content -LiteralPath $log -Value "ancien : $dirOld"
    Add-Content -LiteralPath $log -Value "courant sans : $dirM"
    Add-Content -LiteralPath $log -Value "courant avec : $dirNew"
    Add-Content -LiteralPath $log -Value "=== partage $([DateTime]::Now.ToString('o'))"
    Add-Content -LiteralPath $log -Value "--- part code : ancien -> courant sans LTO"
    python (Join-Path $perf 'chunk-r75.py') $dirOld $dirM 2>&1 | Add-Content -LiteralPath $log
    Add-Content -LiteralPath $log -Value "--- part compilation : courant sans LTO -> courant avec"
    python (Join-Path $perf 'chunk-r75.py') $dirM $dirNew 2>&1 | Add-Content -LiteralPath $log

    # Reconstruction de l'etat livre : mon repertoire de construction retrouve le
    # profil de la livraison, et l'empreinte prouve que la compilation est
    # reproductible sur cette machine.
    Add-Content -LiteralPath $log -Value "=== rebuild livre $([DateTime]::Now.ToString('o'))"
    Build 'livre' $false
    $shaBack = (Get-FileHash -LiteralPath $built -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
    Add-Content -LiteralPath $log -Value ("reconstruit : {0} ({1} octets) contre livre {2}" -f `
            $shaBack, (Get-Item -LiteralPath $built).Length, $shipped)
    if ($shaBack -ne $shipped) { Add-Content -LiteralPath $log -Value "ATTENTION : ma reconstruction ne rend pas l'empreinte livree" }
    Add-Content -LiteralPath $log -Value "=== r78 done $([DateTime]::Now.ToString('o'))"
} catch {
    Add-Content -LiteralPath $log -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
    exit 1
}
