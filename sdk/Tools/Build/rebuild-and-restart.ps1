param(
    [Parameter(Mandatory = $true)][int]$ParentProcessId,
    [Parameter(Mandatory = $true)][string]$Root
)
$ErrorActionPreference = 'Stop'
# The launcher must exit before its own executable can be replaced.
while (Get-Process -Id $ParentProcessId -ErrorAction SilentlyContinue) {
    Start-Sleep -Milliseconds 200
}
Push-Location $Root
try {
    & (Join-Path $Root 'sdk\Tools\Build\workspace.ps1') build release
    $code = $LASTEXITCODE
} finally {
    Pop-Location
}
if ($code -eq 0) {
    Start-Process -FilePath (Join-Path $Root 'Launcher.exe') -WorkingDirectory $Root
    exit 0
}
Write-Host ''
Write-Host "La reconstruction a echoue avec le code $code." -ForegroundColor Red
Write-Host 'La fenetre reste ouverte pour lire les erreurs.'
Read-Host 'Appuyez sur Entree pour fermer'
exit $code
