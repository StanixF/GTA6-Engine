# R80 : juger enfin ma porte de regroupement des rafraichissements (GTA6_FLUSH_OVERLAP).
#
# L'anatomie du 29 novembre, et la marche r79 de ce matin le redisent : environ
# 19 500 rafraichissements par image, ~6 400 Mo examines dont ~6 300 INCHANGES
# (97,9 %), et ~14 200 copies du titre qui, chacune, reflushent TOUTE la liste des
# rafraichissements en attente de l'envoi. Or un rafraichissement lit la memoire du
# titre : seule une ecriture DANS sa plage peut changer ce qu'il copie. Donc la
# grande majorité de ces flushs ne peut lire d'autres octets a cause de la copie qui
# les declenche, et attendre un flush commun ne coute rien.
#
# `GTA6_FLUSH_OVERLAP=1` est code et teste en unites depuis des jours, jamais joue.
# C'est la marche la moins chere qui attaque mon vrai mur : la preparation, pas la carte.
#
# Porte : le MEME binaire de diagnostic des deux cotes (74030f40896b78dc,
# 11 163 648 octets - celui de r79, deja joue ce matin), meme graine, meme cache,
# seule la variable change. Le titre se tue seul entre 218 et 231 s : le harnais
# jette, je l'attrape et je juge le dossier quand meme (lecon r79, README 7-12).
param([int]$Seconds = 300)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$log = Join-Path $perf 'r80.out.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$env:PYTHONIOENCODING = 'utf-8'

$diag = Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.exe'
$sha = (Get-FileHash -LiteralPath $diag -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
Add-Content -LiteralPath $log -Value "=== r80 commence $stamp"
Add-Content -LiteralPath $log -Value ("diag : {0} ({1} octets)" -f $sha, (Get-Item -LiteralPath $diag).Length)
if ($sha -ne '74030f40896b78dc') {
    Add-Content -LiteralPath $log -Value "PORTE-REFUSEE : le binaire de diagnostic a change depuis r79, le comparer serait mentir"
    exit 1
}
if (@(Get-Process | Where-Object { $_.ProcessName -like 'bin-r7*' -or $_.ProcessName -eq 'GTA6' }).Count -gt 0) {
    Add-Content -LiteralPath $log -Value "ARRETE : une course tourne deja"
    exit 1
}

function Play($who, $vars) {
    $fresh = Join-Path $perf "bin-r80-$who-$stamp.exe"
    Copy-Item -LiteralPath $diag -Destination $fresh -Force
    (Get-Item -LiteralPath $fresh).LastWriteTime = Get-Date
    $label = "regroupement-r80-$who"
    $sub = Get-Date -Format 'yyyyMMdd-HHmmss'
    $cache = Join-Path $perf "cache-$label-$sub"
    Copy-Item -LiteralPath (Join-Path $perf 'cache-pref-cut') -Destination $cache -Recurse
    $data = Join-Path $perf "saves-$label-$sub"
    Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
    $presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
    $envs = @('GTA6_KEYS_STOP_AT_ENTRY=1') + $vars
    Add-Content -LiteralPath $log -Value "$who : lance ($($vars -join ' ')) $([DateTime]::Now.ToString('o'))"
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
            -ExactCapture `
            -RelativeCapture `
            -CaptureFrames @(60, 160, 260) `
            -Variables $envs
    } catch {
        Add-Content -LiteralPath $log -Value "$who : jete comme d'habitude en fin de course ($($_.Exception.Message.Split('.')[0]))"
    }
    for ($i = 0; $i -lt 40; $i++) {
        if (@(Get-Process | Where-Object { $_.ProcessName -like 'bin-r80*' }).Count -eq 0) { break }
        Start-Sleep -Seconds 5
    }
    $dirs = @(Get-ChildItem -LiteralPath $perf -Directory -Filter "2026*-$label*" |
        Where-Object { $_.Name -notlike 'saves-*' -and $_.Name -notlike 'cache-*' } | Sort-Object Name)
    if ($dirs.Count -eq 0) { return $null }
    return $dirs[-1].FullName
}

try {
    $dirA = Play 'sans' @()
    $dirB = Play 'avec' @('GTA6_FLUSH_OVERLAP=1')
    if (-not $dirA -or -not $dirB) { Add-Content -LiteralPath $log -Value "ARRETE : dossier de course manquant"; exit 1 }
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
    Add-Content -LiteralPath $log -Value "=== r80 done $([DateTime]::Now.ToString('o'))"
} catch {
    Add-Content -LiteralPath $log -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
    exit 1
}
