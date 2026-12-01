# Sondage : l'image du film d'introduction change-t-elle vraiment ?
#
# La course de preflight du 1er decembre a pose l'entree en jeu a la
# presentation 2133 (journal : « play entry seen; frame=2133 draws=2413 »),
# capture trois images RGBA 3840x2160 aux ecarts 5, 25 et 60, et les trois
# portent la MEME empreinte de pixels. Or le travail soumis, lui, bouge
# (2 807 dessins a 2283, 841 a 2433, 0 a 2583, 127 a 2629), et le titre meurt
# 172 s apres l'entree sur son propre point d'arret dans son module d'images.
# Deux lectures possibles, et l'une invalidait ma porte sans rien dire :
#   A. le film du titre ne decode pas : l'ecran reste noir, ma capture dit vrai ;
#   B. ma capture relit la MEME ressource : mes images sont fausses, et une
#      porte A/A dessus passerait pour rien.
# Le sondage joue DONC cinq captures exactes espacees et trois captures d'ecran
# du bureau dans la MEME course. Si l'ecran bouge pendant que mes captures
# exactes ne bougent pas, c'est B : la porte est arretee jusqu'a reparer la
# capture. Si rien ne bouge nulle part alors que le travail soumis bouge, c'est
# A : la scene n'est pas tenable et la porte A/A n'a rien a juger.
#
# La duree est choisie pour finir AVANT l'arret du titre (entree vers 100 s,
# arret vers 270 s), et le rapport passe meme si le harness echoue : le sondage
# cherche ce que le titre faisait avant de s'arreter, pas une course propre.
param(
    [int]$Seconds = 200
)

$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$seed = Join-Path $here 'saves-optiscaler-gameplay-preflight'
if (-not (Test-Path -LiteralPath $seed)) { throw "graine absente: $seed" }
$data = Join-Path $here ('saves-probe-frozen-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
Copy-Item -LiteralPath $seed -Destination $data -Recurse
$cache = Join-Path $here 'cache-pref-cut'
if (-not (Test-Path -LiteralPath $cache)) { throw "cache chauffe absent: $cache" }

$presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" }) -join ','

$harnessArgs = @{
    Seconds = $Seconds
    Label = 'probe-frozen'
    SceneId = 'probe-frozen'
    DataDir = $data
    CacheMode = 'warm'
    CacheDir = $cache
    RequireGameplayAfter = 150
    MinimumDraws = 2000
    KeysFrames = $presses
    ExactCapture = $true
    RelativeCapture = $true
    CaptureFrames = @(5, 25, 60, 100, 140)
    CaptureAt = @(130, 160, 190)
    Variables = @('GTA6_KEYS_STOP_AT_ENTRY=1')
}
$failure = $null
try {
    & (Join-Path $here 'run-direct-diag.ps1') @harnessArgs
} catch {
    $failure = ($_.Exception.Message -split "`r?`n")[0]
    Write-Host ("HARNESS_ECHEC=" + $failure)
}

$dir = @(Get-ChildItem -LiteralPath $here -Directory -Filter '*-probe-frozen' |
    Sort-Object Name -Descending)[0].FullName
Write-Host ("PROBE_DIR=" + $dir)
# Le rapport ecrit des mots accentues : sans UTF-8 a la sortie, la console
# francaise fait echouer le script sur un caractere, pas sur le verdict.
$env:PYTHONIOENCODING = 'utf-8'
python (Join-Path $here 'probe-frozen-report.py') $dir
$reportExit = $LASTEXITCODE
if ($failure -and $reportExit -eq 0) { Write-Host ("RAPPORT_RENDU_MALGRE=" + $failure) }
exit $reportExit
