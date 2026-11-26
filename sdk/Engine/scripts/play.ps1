# Compatibility wrapper. The canonical launcher lives at the game root.
$gameRoot = Split-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) -Parent
param(
    [Parameter(Mandatory = $true)][string]$Game,
    [ValidateSet('debug', 'release', 'diag')][string]$Configuration = 'release',
    [string]$Profile = 'baseline',
    [string]$Exe,
    [string]$Cache = (Join-Path $gameRoot 'cache'),
    [string]$Data = (Join-Path $gameRoot 'saves'),
    [string]$WorkDirectory = (Join-Path $gameRoot 'logs'),
    [string]$Log,
    [string]$Config,
    [switch]$Remember
)
& (Join-Path $PSScriptRoot '..\..\Tools\Build\play.ps1') @PSBoundParameters
exit $LASTEXITCODE
