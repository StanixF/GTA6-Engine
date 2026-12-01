# R79b : le second bras seulement, et le jugement a la main.
#
# Le harnais jette a la fin de CHAQUE course de diagnostic (le titre se tue lui-meme
# entre 218 et 231 s, verifie sur trois courses du 1er decembre : 07:54:17->07:58:02,
# 07:58:34->08:02:12, 08:59:14->09:03:05). Ce n'est pas ma compilation : c'est le titre.
# Le premier bras (20261201-095859-diviseur-r79-un) a donc rendu ses trois captures
# exactes et ses 21 lignes tenues AVANT de jeter mon script. Je ne rejoue pas le
# diviseur 1, je joue le diviseur 2 et je juge les deux dossiers.
#
# Porte : le binaire de diagnostic doit porter la MEME empreinte que le bras deja joue
# (74030f40896b78dc, 11 163 648 octets) - sinon je comparerais deux moteurs.
param(
    [int]$Seconds = 300,
    [string]$UnDir = '20261201-095859-diviseur-r79-un'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$perf = $PSScriptRoot
$log = Join-Path $perf 'r79.out.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$out = Join-Path $perf 'r79-qualite'
$env:PYTHONIOENCODING = 'utf-8'

$diag = Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.exe'
$sha = (Get-FileHash -LiteralPath $diag -Algorithm SHA256).Hash.Substring(0, 16).ToLower()
$bytes = (Get-Item -LiteralPath $diag).Length
Add-Content -LiteralPath $log -Value "=== r79b commence $stamp (second bras seul)"
Add-Content -LiteralPath $log -Value ("diag : {0} ({1} octets)" -f $sha, $bytes)
if ($sha -ne '74030f40896b78dc' -or $bytes -ne 11163648) {
    Add-Content -LiteralPath $log -Value "PORTE-REFUSEE : le binaire de diagnostic n'est plus celui du premier bras"
    exit 1
}
if (@(Get-Process -Name 'GTA6' -ErrorAction SilentlyContinue).Count -gt 0) {
    Add-Content -LiteralPath $log -Value "ARRETE : un GTA6 tourne deja"
    exit 1
}

$fresh = Join-Path $perf "bin-r79-deux-$stamp.exe"
Copy-Item -LiteralPath $diag -Destination $fresh -Force
(Get-Item -LiteralPath $fresh).LastWriteTime = Get-Date
$label = 'diviseur-r79b-deux'
$sub = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $perf "cache-$label-$sub"
Copy-Item -LiteralPath (Join-Path $perf 'cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $perf "saves-$label-$sub"
Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
$presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })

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
        -Variables @('GTA6_KEYS_STOP_AT_ENTRY=1', 'GTA6_RT_SCALE=2')
} catch {
    Add-Content -LiteralPath $log -Value "deux : jete comme d'habitude en fin de course ($($_.Exception.Message.Split('.')[0]))"
}
for ($i = 0; $i -lt 40; $i++) {
    if (@(Get-Process -Name 'GTA6' -ErrorAction SilentlyContinue).Count -eq 0) { break }
    Start-Sleep -Seconds 5
}

$dirs = @(Get-ChildItem -LiteralPath $perf -Directory -Filter "2026*-$label*" | Sort-Object Name)
if ($dirs.Count -eq 0) { Add-Content -LiteralPath $log -Value "ARRETE : aucun dossier pour $label"; exit 1 }
$dirB = $dirs[-1].FullName
$dirA = Join-Path $perf $UnDir
Add-Content -LiteralPath $log -Value "un   : $dirA"
Add-Content -LiteralPath $log -Value "deux : $dirB"

if (-not (Test-Path -LiteralPath $out)) { New-Item -ItemType Directory -Path $out | Out-Null }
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
    foreach ($s in $shots) {
        Copy-Item -LiteralPath $s.FullName -Destination (Join-Path $out "$($pair[0])-$($s.Name)") -Force
        Add-Content -LiteralPath $log -Value ("image {0}-{1} : {2} octets" -f $pair[0], $s.Name, $s.Length)
    }
}
Add-Content -LiteralPath $log -Value "=== jugement $([DateTime]::Now.ToString('o'))"
python (Join-Path $perf 'chunk-r75.py') $dirA $dirB 2>&1 | Add-Content -LiteralPath $log
Add-Content -LiteralPath $log -Value "=== comparatif images $([DateTime]::Now.ToString('o'))"
python (Join-Path $perf 'quality-r79.py') $dirA $dirB $out 2>&1 | Add-Content -LiteralPath $log
Add-Content -LiteralPath $log -Value "=== r79 done $([DateTime]::Now.ToString('o'))"
