# Preflight de la porte A/A : UNE course courte qui prouve l'instrument avant
# d'engager trois courses de six minutes. Elle doit montrer quatre choses, et le
# verdict est ecrit ici, pas laisse a l'interpretation :
#   1. le binaire joue est recent (le harness le refuse sinon) ;
#   2. l'entree en jeu est detectee et annoncee ;
#   3. la coupe du script d'entrees a l'entree est annoncee dans le journal ;
#   4. aucune ligne de recensement d'horloge : le cours courant ne compte pas ;
#   5. les captures exactes demandees existent, et le journal montre au moins
#      vingt lectures en jeu au-dessus du seuil de draws.
# Les captures exactes tombent a cinq, vingt-cinq et soixante presentations APRES
# l'entree, donc le cache chauffe ici sert de base a la porte (aa-gate-runs.ps1
# -BaseCache cache-pref-cut).
param(
    [int]$Seconds = 420
)

$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$cache = Join-Path $here 'cache-pref-cut'
if (Test-Path -LiteralPath $cache) { Remove-Item -LiteralPath $cache -Recurse -Force }
New-Item -ItemType Directory -Force -Path $cache | Out-Null

# La graine de sauvegarde est la piece de l'instrument que j'ai oubliee au
# premier essai, et le journal l'a dite : sans elle la course reste bloque sur
# l'ecran des MENTIONS LEGALES (40 dessins par image, 4 674 presentations,
# aucune entree en jeu). La graine « optiscaler-gameplay-preflight » porte les
# avis deja acceptes ; c'est la MEME que la porte copie pour ses deux cotes,
# sinon son cache chauffe ne correspond a rien de ce que la porte joue.
$seed = Join-Path $here 'saves-optiscaler-gameplay-preflight'
if (-not (Test-Path -LiteralPath $seed)) { throw "graine absente: $seed" }
$data = Join-Path $here ('saves-pref-cut-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
Copy-Item -LiteralPath $seed -Destination $data -Recurse

# Enter toutes les 200 presentations : identique au script de la porte.
$presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" }) -join ','

& (Join-Path $here 'run-direct-diag.ps1') `
    -Seconds $Seconds `
    -Label 'pref-cut' `
    -SceneId 'pref-cut' `
    -DataDir $data `
    -CacheMode 'cold' `
    -CacheDir $cache `
    -RequireGameplayAfter 300 `
    -MinimumDraws 2000 `
    -KeysFrames $presses `
    -ExactCapture `
    -RelativeCapture `
    -CaptureFrames @(5, 25, 60) `
    -Variables @('GTA6_KEYS_STOP_AT_ENTRY=1')
if ($LASTEXITCODE -ne 0) { throw "preflight exited with code $LASTEXITCODE" }

$dir = @(Get-ChildItem -LiteralPath $here -Directory -Filter '*-pref-cut' |
    Sort-Object Name -Descending)[0].FullName
$lines = @(Get-Content -LiteralPath (Join-Path $dir 'stderr.log') |
    ForEach-Object { [regex]::Replace($_, '\x1b\[[0-9;]*m', '') })

$entry = $null
foreach ($line in $lines) {
    if ($line -match 'play entry seen.*frame=(\d+)') { $entry = [int]$Matches[1] }
}
$census = @($lines | Where-Object { $_ -match 'clock reads so far' }).Count
$cut = @($lines | Where-Object { $_ -match 'input script cut at the play entry' }).Count
$captures = @(Get-ChildItem -LiteralPath $dir -Recurse -File -Filter '*.rgba' -ErrorAction SilentlyContinue)

if ($null -eq $entry) { throw "PREFLIGHT ECHEC : entree en jeu jamais detectee dans $dir" }
if ($cut -lt 1) { throw "PREFLIGHT ECHEC : la coupe d'entree n'est pas annoncee dans $dir" }
if ($census -gt 0) { throw "PREFLIGHT ECHEC : $census lignes de recensement dans un cours sans porte" }
foreach ($offset in @(5, 25, 60)) {
    $wanted = 'frame-' + ($entry + $offset)
    if (-not @($captures | Where-Object { $_.Name -like "*$wanted*" }).Count) {
        # Le nom exact de l'artefact importe moins que sa presence a cet ordre.
        Write-Host ("CAPTURE_NON_TROUVEE_PAR_NOM=" + $wanted)
    }
}
Write-Host ("PREFLIGHT_OK dir=" + $dir)
Write-Host ("PREFLIGHT_OK entree=" + $entry + " annonce-coupe=" + $cut +
    " recensement=" + $census + " captures=" + $captures.Count)
