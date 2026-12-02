$root = 'D:\Grand Theft Auto VI'
$log = Join-Path $root 'preuves\2026-12-02\portes.log'
$manifest = Join-Path $root 'sdk\Engine\Cargo.toml'
$env:CARGO_TARGET_DIR = Join-Path $root 'sdk\Build\rust'
Set-Location (Join-Path $root 'sdk\Engine')
New-Item -ItemType Directory -Force -Path (Split-Path $log) | Out-Null

function Joue($nom, $args_) {
    Add-Content -Path $log ("=== {0}  {1}" -f $nom, (Get-Date -Format 'o'))
    & cargo @args_ --manifest-path $manifest >> $log 2>&1
    $code = $LASTEXITCODE
    Add-Content -Path $log ("--- {0} : code {1}" -f $nom, $code)
    return $code
}

Add-Content -Path $log ("DEBUT des portes  " + (Get-Date -Format 'o'))
$codes = @{}
$codes['fmt'] = Joue 'fmt' @('fmt', '--all', '--check')
$codes['clippy-workspace'] = Joue 'clippy workspace' @('clippy', '--workspace', '--all-targets', '--', '-D', 'warnings')
$codes['clippy-diag'] = Joue 'clippy diag' @('clippy', '-p', 'gta6', '--profile', 'diag', '--features', 'diagnostics', '--', '-D', 'warnings')
$codes['clippy-graphics-diag'] = Joue 'clippy graphics diag' @('clippy', '-p', 'gta6-graphics', '--features', 'diagnostics', '--', '-D', 'warnings')
$codes['test-workspace'] = Joue 'tests workspace' @('test', '--workspace')
$codes['test-graphics-diag'] = Joue 'tests graphics diag' @('test', '-p', 'gta6-graphics', '--features', 'diagnostics')
Add-Content -Path $log '=== construction de livraison (release, LTO globale)'
& (Join-Path $root 'sdk\Tools\Build\build-for-install.ps1') -Configuration release >> $log 2>&1
$codes['build-release'] = $LASTEXITCODE
Add-Content -Path $log ("--- build release : code " + $codes['build-release'])
Add-Content -Path $log ('FIN ' + (Get-Date -Format 'o'))
foreach ($k in $codes.Keys) { Add-Content -Path $log ("RESULTAT {0} = {1}" -f $k, $codes[$k]) }
