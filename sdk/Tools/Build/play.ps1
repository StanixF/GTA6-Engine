# Canonical launcher for normal play. Game data, caches, saves and logs stay
# outside the source tree. Performance switches come only from a profile.
param(
    [string]$Game,
    [ValidateSet('debug', 'release', 'diag')][string]$Configuration = 'release',
    [string]$Profile = 'baseline',
    [string]$Exe,
    [string]$Cache,
    [string]$Data,
    [string]$WorkDirectory,
    [string]$Log,
    [string]$Config,
    [switch]$Remember
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
. (Join-Path $PSScriptRoot 'profiles.ps1')
. (Join-Path $PSScriptRoot 'runtime.ps1')

$root = Split-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) -Parent

function Get-SavedGame {
    $candidates = @(
        (Join-Path $root 'cfg\game_path.txt')
    )
    foreach ($candidate in $candidates) {
        if (-not (Test-Path -LiteralPath $candidate -PathType Leaf)) { continue }
        $value = (Read-GTA6Utf8File -Path $candidate).Trim()
        if ($value) { return $value }
    }
    $null
}

function Resolve-GamePath {
    param([string]$Value)
    if ([string]::IsNullOrWhiteSpace($Value)) { $Value = Get-SavedGame }
    if ([string]::IsNullOrWhiteSpace($Value)) { $Value = $env:GTA6_GAME_DIR }
    if ([string]::IsNullOrWhiteSpace($Value)) {
        throw 'No game selected. Pass -Game <folder-or-exe>, or select it once with Launcher.exe.'
    }
    $full = Resolve-FullPath $Value
    if (Test-Path -LiteralPath $full -PathType Container) {
        $full = Join-Path $full 'game_scarlett_master.exe'
    }
    if (-not (Test-Path -LiteralPath $full -PathType Leaf)) {
        throw "Game executable not found: $full"
    }
    $full
}

if ([string]::IsNullOrWhiteSpace($Exe)) {
    $Exe = Join-Path $root "sdk\Build\package\$Configuration\GTA6.exe"
}
$Exe = Resolve-FullPath $Exe
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "GTA VI engine not found: $Exe" }
$Config = Resolve-GTA6Config -Config $Config -Executable $Exe
if ($Config) { $env:GTA6_CONFIG = $Config }
if ([string]::IsNullOrWhiteSpace($Cache)) { $Cache = $env:GTA6_CACHE_DIR }
if ([string]::IsNullOrWhiteSpace($Data)) { $Data = $env:GTA6_DATA_DIR }
if ([string]::IsNullOrWhiteSpace($Cache) -and -not $Config) { $Cache = Join-Path $root 'cache' }
if ([string]::IsNullOrWhiteSpace($Data) -and -not $Config) { $Data = Join-Path $root 'saves' }
if ([string]::IsNullOrWhiteSpace($WorkDirectory)) { $WorkDirectory = Join-Path $root 'logs' }
$Game = Resolve-GamePath $Game
$runtimeDirectories = [System.Collections.Generic.List[string]]::new()
if ($Cache) { $Cache = Assert-OutsideWorkspace $Cache; $runtimeDirectories.Add($Cache) }
if ($Data) { $Data = Assert-OutsideWorkspace $Data; $runtimeDirectories.Add($Data) }
$WorkDirectory = Assert-OutsideWorkspace $WorkDirectory
$runtimeDirectories.Add($WorkDirectory)
New-Item -ItemType Directory -Force -Path $runtimeDirectories.ToArray() | Out-Null

if ([string]::IsNullOrWhiteSpace($Log)) {
    $Log = Join-Path $WorkDirectory ("GTA6-{0:yyyyMMdd-HHmmss}.log" -f [DateTime]::Now)
}
$Log = Assert-OutsideWorkspace $Log
New-Item -ItemType Directory -Force -Path (Split-Path $Log -Parent) | Out-Null

$selectedProfile = Set-GTA6ProfileEnvironment -Name $Profile
if ($Cache) { $env:GTA6_CACHE_DIR = $Cache }
if ($Data) { $env:GTA6_DATA_DIR = $Data }
if ($Config) { $env:GTA6_CONFIG = $Config }
if ($Remember) {
    $saved = Join-Path $root 'cfg\game_path.txt'
    New-Item -ItemType Directory -Force -Path (Split-Path $saved -Parent) | Out-Null
    [System.IO.File]::WriteAllText($saved, (Split-Path $Game -Parent) + "`n", [System.Text.UTF8Encoding]::new($false))
}

Write-Host "GTA VI profile  : $($selectedProfile.Name) - $($selectedProfile.Description)"
Write-Host "Game            : $Game"
Write-Host "Executable      : $Exe"
Write-Host "Log             : $Log"
$started = [DateTime]::UtcNow
$captureId = [Guid]::NewGuid().ToString('N')
$stdout = Join-Path $WorkDirectory "GTA6-$captureId.stdout.log"
$stderr = Join-Path $WorkDirectory "GTA6-$captureId.stderr.log"
$active = $null
$code = 1
$runError = ''
Push-Location $WorkDirectory
try {
    # Launcher.exe only installs and maintains the game. Normal play belongs to
    # GTA6.exe directly, whether this script or the desktop shortcut starts it.
    $active = Start-Process -FilePath $Exe -ArgumentList @('run', "`"$Game`"", '--execute') `
        -WorkingDirectory $WorkDirectory -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
    $null = $active.Handle
    $null = $active.WaitForExit()
    $code = [int]$active.ExitCode
} catch {
    $runError = $_.Exception.Message
    if ($null -ne $active -and -not $active.HasExited) {
        try {
            Stop-ProcessTree -ProcessId $active.Id
            $null = $active.WaitForExit(5000)
            if (-not $active.HasExited) { $runError += ' The process tree did not stop.' }
        } catch {
            $runError += ' ' + $_.Exception.Message
        }
    }
    $code = 1
} finally {
    Pop-Location
}
$stdoutText = if (Test-Path -LiteralPath $stdout) { [System.IO.File]::ReadAllText($stdout) } else { '' }
$stderrText = if (Test-Path -LiteralPath $stderr) { [System.IO.File]::ReadAllText($stderr) } else { '' }
($stdoutText + "`n" + $stderrText) | Tee-Object -FilePath $Log
if ($runError) { Write-Host "GTA VI error: $runError"; $code = 1 }
$global:LASTEXITCODE = $code
$elapsed = ([DateTime]::UtcNow - $started).TotalSeconds
Write-Host ("GTA VI exited with {0} after {1:N1} s. Log: {2}" -f $code, $elapsed, $Log)
exit $code
