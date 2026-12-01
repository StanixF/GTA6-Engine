# R81b : rejouer la paire de confirmation sur le binaire LIVRE.
#
# La premiere tentative (10:39) a livre un binaire neuf (6ec7144105723c32,
# 8 685 056 octets, predicesseur conserve) mais son bras sans n'a jamais passe
# la porte d'entree : 20 lignes de budget, 561 a 836 dessins, zero ligne au
#-dessus de 2 000. Son bras avec, lui, tenait (17 lignes, mediane 522,10 ms).
# Une paire ne se juge pas avec un seul bras : je rejoue les DEUX a la suite,
# dans le meme ordre, sur le MEME fichier, pour qu'ils aient le meme temps de
# veille et la meme fenetre au premier plan.
#
# Regles gardees : 300 s par bras, jugement sur les images a plus de 2 000
# dessins, rejet attrape (le titre se tue entre 218 et 231 s), et empreinte
# verifiee des deux cotes avant de lancer.
param([int]$Seconds = 300)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$log = Join-Path $perf 'r81b.out.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$env:PYTHONIOENCODING = 'utf-8'
$played = Join-Path $root 'GTA6.exe'
$sha = (Get-FileHash -LiteralPath $played -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
$bytes = (Get-Item -LiteralPath $played).Length
Add-Content -LiteralPath $log -Value "=== r81b commence $stamp"
Add-Content -LiteralPath $log -Value ("livre : {0} ({1} octets)" -f $sha, $bytes)
if ($sha -ne '6ec7144105723c32' -or $bytes -ne 8685056) {
    Add-Content -LiteralPath $log -Value "PORTE-REFUSEE : la racine ne porte pas le binaire livre a 10:39"
    exit 1
}
if (@(Get-Process | Where-Object { $_.ProcessName -like 'bin-r81*' -or $_.ProcessName -eq 'GTA6' }).Count -gt 0) {
    Add-Content -LiteralPath $log -Value 'ARRETE : une course tourne deja'
    exit 1
}

function Play($who, $vars) {
    $fresh = Join-Path $perf "bin-r81b-$who-$stamp.exe"
    Copy-Item -LiteralPath $played -Destination $fresh -Force
    (Get-Item -LiteralPath $fresh).LastWriteTime = Get-Date
    $label = "livre-r81b-$who"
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
            -RequireGameplayAfter ([Math]::Min(150, $Seconds - 30)) `
            -MinimumDraws 2000 `
            -KeysFrames ($presses -join ',') `
            -CaptureAt @(60, 160, 260) `
            -Variables $envs
    } catch {
        Add-Content -LiteralPath $log -Value "$who : jete en fin de course ($($_.Exception.Message.Split('.')[0]))"
    }
    for ($i = 0; $i -lt 40; $i++) {
        if (@(Get-Process | Where-Object { $_.ProcessName -like 'bin-r81b*' }).Count -eq 0) { break }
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
    $ok = $true
    foreach ($pair in @(@('sans', $dirA), @('avec', $dirB))) {
        $text = Get-Content -LiteralPath (Join-Path $pair[1] 'stderr.log') -Raw -Encoding UTF8
        $held = 0
        foreach ($m in [regex]::Matches($text, '([0-9.]+) draws/frame')) {
            if ([double]$m.Groups[1].Value -ge 2000) { $held += 1 }
        }
        Add-Content -LiteralPath $log -Value "$($pair[0]) : lignes tenues $held"
        if ($held -lt 3) { $ok = $false }
    }
    if (-not $ok) { Add-Content -LiteralPath $log -Value 'PORTE-REFUSEE : un bras ne tient pas, aucun chiffre'; exit 1 }
    Add-Content -LiteralPath $log -Value "=== jugement $([DateTime]::Now.ToString('o'))"
    python (Join-Path $perf 'chunk-r75.py') $dirA $dirB 2>&1 | Add-Content -LiteralPath $log
    Add-Content -LiteralPath $log -Value "=== r81b done $([DateTime]::Now.ToString('o'))"
} catch {
    Add-Content -LiteralPath $log -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
    exit 1
}
