# R77 (suite) : le deuxieme bras seulement, et le jugement a la main.
#
# Le bras « avant » est deja joue (dossier 20261201-091457-compilation-r77-avant :
# 40 lignes de budget, 21 tenues a 2 000 dessins et plus). Le harnais a jete a la
# fin parce que ma version livree ne produit PAS de captures exactes - le
# repertoire exact-capture est vide, la machinerie est dans la saveur de
# diagnostic. Le jeu, lui, a tourne les 300 secondes avec l'environnement prevu.
#
# Je garde donc le MEME environnement des deux cotes (y compris les variables de
# capture que le release ignore) : sinon je comparerais deux regimes de
# preparation differents, et mon plancher de bruit de 10 % n'y changerait rien.
# Le dossier de course ne recevra pas de summary.json : c'est chunk-r75.py qui
# juge, il ne lit que stderr.log. La provenance des deux binaires est relevee
# ici par sha256 + taille, pas par un horodatage.
param(
    [int]$Seconds = 300,
    [string]$Before = 'sdk\Build\GTA6-avant-lto.exe',
    [string]$After = 'sdk\Build\package\release\GTA6.exe',
    [string]$BeforeDir = '20261201-091457-compilation-r77-avant'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $PSScriptRoot 'lto-r77.out.log'

function Stage($exe, $who) {
    $fresh = Join-Path $root "cache\perf-test\bin-r77-$who-$stamp.exe"
    Copy-Item -LiteralPath (Join-Path $root $exe) -Destination $fresh -Force
    (Get-Item -LiteralPath $fresh).LastWriteTime = Get-Date
    return $fresh
}

function Play($fresh, $who) {
    $label = "compilation-r77-$who"
    $sub = Get-Date -Format 'yyyyMMdd-HHmmss'
    $cache = Join-Path $root "cache\perf-test\cache-$label-$sub"
    Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\cache-pref-cut') -Destination $cache -Recurse
    $data = Join-Path $root "cache\perf-test\saves-$label-$sub"
    Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
    $presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
    Add-Content -LiteralPath $log -Value "$who : lance (fraction) $fresh $((Get-Item -LiteralPath $fresh).Length) octets $([DateTime]::Now.ToString('o'))"
    try {
        & (Join-Path $PSScriptRoot 'run-direct-diag.ps1') `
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
    $dirs = @(Get-ChildItem -LiteralPath $PSScriptRoot -Directory -Filter "2026*-compilation-r77-$who*" | Sort-Object Name)
    if ($dirs.Count -eq 0) { return $null }
    return $dirs[-1].FullName
}

try {
    $shaBefore = (Get-FileHash -LiteralPath (Join-Path $root $Before) -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
    $shaAfter = (Get-FileHash -LiteralPath (Join-Path $root $After) -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
    Add-Content -LiteralPath $log -Value "=== r77 bras 2 $stamp"
    Add-Content -LiteralPath $log -Value ("avant : {0} ({1} octets)" -f $shaBefore, (Get-Item -LiteralPath (Join-Path $root $Before)).Length)
    Add-Content -LiteralPath $log -Value ("apres : {0} ({1} octets)" -f $shaAfter, (Get-Item -LiteralPath (Join-Path $root $After)).Length)
    if ($shaBefore -eq $shaAfter) {
        Add-Content -LiteralPath $log -Value "PORTE-REFUSEE : le rebuild n'a rien change"
        exit 1
    }
    $dirB = Play (Stage $After 'apres') 'apres'
    $dirA = Join-Path $PSScriptRoot $BeforeDir
    if (-not $dirB) { Add-Content -LiteralPath $log -Value "ARRETE : dossier du second bras introuvable"; exit 1 }
    Add-Content -LiteralPath $log -Value "avant : $dirA"
    Add-Content -LiteralPath $log -Value "apres : $dirB"
    Add-Content -LiteralPath $log -Value "=== jugement $([DateTime]::Now.ToString('o'))"
    python (Join-Path $PSScriptRoot 'chunk-r75.py') $dirA $dirB 2>&1 | Add-Content -LiteralPath $log
    Add-Content -LiteralPath $log -Value "=== r77 done $([DateTime]::Now.ToString('o'))"
} catch {
    Add-Content -LiteralPath $log -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
    exit 1
}
