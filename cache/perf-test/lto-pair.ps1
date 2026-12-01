# R77 : juger ma compilation, pas un interrupteur.
#
# Pourquoi ca passe avant toute autre ligne. [profile.release] ne portait que
# debug = "line-tables-only" : ni LTO, ni codegen-units. Le defaut de cargo est
# seize unites de generation par crate et aucune optimisation a l'edition de
# liens, ce qui veut dire qu'un appel chaud de `victory` vers `gta6-graphics`
# n'a jamais pu etre inlinie. Or deux tiers de mon image jouee sont mon
# processeur qui travaille (r75 : 179,9 ms de preparation sur 385,7 ms d'image).
# Changer la compilation ne peut pas deplacer un pixel : le seul risque est
# qu'elle soit plus lente.
#
# Ce n'est pas une paire d'environnement : les DEUX binaires different, et c'est
# voulu. La porte est donc l'inverse d'habitude - il faut des shas de moteur
# DIFFERENTS, un sha de reglages identique, et le meme environnement sauf les
# chemins de course.
#
# Le plancher de bruit est connu (10 % sur une paire identique, README 6.2) :
# je ne cite un gain d'image qu'au-dela, et je regarde d'abord ou tombe la
# preparation, le poste que la compilation est censee bouger.
#
# Le temoin " avant " est le binaire livre du 1er decembre (5f813c67..., 9 071 616
# octets), conserve avant la reconstruction. Sa copie est fraiche parce que mon
# harnais refuse un executable plus vieux que la source - ici la source a change
# (le profil), et c'est exactement ce que je mesure. Sa provenance est la taille
# et le sha graves dans summary.json, pas l'horodatage.
param(
    [int]$Seconds = 300,
    [string]$Before = 'sdk\Build\GTA6-avant-lto.exe',
    [string]$After = 'sdk\Build\package\release\GTA6.exe',
    [switch]$Preflight
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
if ($Preflight) {
    $Seconds = 150
}
$log = Join-Path $PSScriptRoot 'lto-r77.out.log'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'

function Arm($exe, $who) {
    $fresh = Join-Path $root "cache\perf-test\bin-r77-$who-$stamp.exe"
    Copy-Item -LiteralPath (Join-Path $root $exe) -Destination $fresh -Force
    # My harness refuses any binary older than the source, and here the source
    # DID change (the profile) - that is the whole experiment. So the witness
    # arm gets a fresh stamp to pass the guard; its real identity is the
    # SHA-256 and the byte count that summary.json engraves for both arms.
    (Get-Item -LiteralPath $fresh).LastWriteTime = Get-Date
    $label = "compilation-r77-$who"
    $sub = Get-Date -Format 'yyyyMMdd-HHmmss'
    $cache = Join-Path $root "cache\perf-test\cache-$label-$sub"
    Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\cache-pref-cut') -Destination $cache -Recurse
    $data = Join-Path $root "cache\perf-test\saves-$label-$sub"
    Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
    $presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
    $captures = if ($Preflight) { @(15) } else { @(60, 160, 260) }
    Add-Content -LiteralPath $log -Value "$who : lance $fresh ($( (Get-Item $fresh).Length ) octets) $([DateTime]::Now.ToString('o'))"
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
        -CaptureFrames $captures `
        -Variables @('GTA6_KEYS_STOP_AT_ENTRY=1')
}

function Wait-End($who) {
    for ($i = 0; $i -lt 90; $i++) {
        $alive = @(Get-Process -Name 'GTA6' -ErrorAction SilentlyContinue).Count
        $dir = Newest $who
        if ($dir) {
            $sm = Join-Path $dir 'summary.json'
            if ($alive -eq 0 -and (Test-Path -LiteralPath $sm) -and (Get-Item $sm).Length -gt 1000) {
                Add-Content -LiteralPath $log -Value "$who : finie ($dir) $([DateTime]::Now.ToString('o'))"
                return $dir
            }
        } elseif ($alive -eq 0 -and $i -gt 6) {
            Add-Content -LiteralPath $log -Value "$who : aucun dossier trouve"
            return $null
        }
        Start-Sleep -Seconds 10
    }
    Add-Content -LiteralPath $log -Value "$who : attente epuisee"
    return (Newest $who)
}

function Newest($who) {
    $dirs = @(Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot ".") -Directory -Filter "2026*-compilation-r77-$who*" -ErrorAction SilentlyContinue |
        Sort-Object Name)
    if ($dirs.Count -eq 0) { return $null }
    return $dirs[-1].FullName
}

try {
    Add-Content -LiteralPath $log -Value "=== r77 commence $stamp (seconds $Seconds, avant $Before, apres $After)"
    $a = Arm $Before 'avant'
    $dirA = Wait-End 'avant'
    $b = Arm $After 'apres'
    $dirB = Wait-End 'apres'
    if (-not $dirA -or -not $dirB) {
        Add-Content -LiteralPath $log -Value "ARRETE : dossier de course manquant"
        exit 1
    }
    $smA = Get-Content -LiteralPath (Join-Path $dirA 'summary.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $smB = Get-Content -LiteralPath (Join-Path $dirB 'summary.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    Add-Content -LiteralPath $log -Value ("avant : moteur {0} reglages {1} octets {2} sortie {3}" -f `
            $smA.engineSha256.Substring(0,16), $smA.settingsSha256.Substring(0,16), $smA.engineBytes, $smA.exitCode)
    Add-Content -LiteralPath $log -Value ("apres : moteur {0} reglages {1} octets {2} sortie {3}" -f `
            $smB.engineSha256.Substring(0,16), $smB.settingsSha256.Substring(0,16), $smB.engineBytes, $smB.exitCode)
    if ($smA.engineSha256 -eq $smB.engineSha256) {
        Add-Content -LiteralPath $log -Value "PORTE-REFUSEE : les deux courses ont joue le meme binaire"
        exit 1
    }
    if ($smA.settingsSha256 -ne $smB.settingsSha256) {
        Add-Content -LiteralPath $log -Value "PORTE-REFUSEE : reglages differents"
        exit 1
    }
    Add-Content -LiteralPath $log -Value "=== paire $([DateTime]::Now.ToString('o'))"
    python (Join-Path $PSScriptRoot 'pair-summary.py') $dirA $dirB 2000 2>&1 |
        Out-File -FilePath (Join-Path $PSScriptRoot 'lto-r77-summary.txt') -Encoding utf8
    Get-Content -LiteralPath (Join-Path $PSScriptRoot 'lto-r77-summary.txt') -Encoding UTF8 |
        Add-Content -LiteralPath $log
    python (Join-Path $PSScriptRoot 'diff-pair.py') $dirA $dirB 2>&1 | Add-Content -LiteralPath $log
    Add-Content -LiteralPath $log -Value "=== r77 done $([DateTime]::Now.ToString('o'))"
} catch {
    Add-Content -LiteralPath $log -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
    exit 1
}
