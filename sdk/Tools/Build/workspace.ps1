# Single source of truth for Build / Test / Play / Profile / Verify.
# Root .bat files are intentionally thin wrappers around this dispatcher.
param(
    [Parameter(Position = 0)]
    [ValidateSet('help', 'doctor', 'build', 'test', 'play', 'profile', 'profiles', 'verify')]
    [string]$Command = 'help',
    [Parameter(Position = 1)]
    [ValidateSet('debug', 'release', 'diag')][string]$Configuration = 'release',
    [string]$Game,
    [string]$Profile = 'baseline',
    [string]$CompareProfile,
    [string]$Scenario = 'manual',
    [int]$Seconds = 300,
    [int]$WarmupSeconds = 30,
    [int]$Pairs = 1,
    [switch]$SkipRustTests,
    [switch]$SkipNativeTests,
    [switch]$SkipLint,
    [switch]$DryRun
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = Split-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) -Parent
$manifest = Join-Path $root 'sdk\Engine\Cargo.toml'
$nativeSource = Join-Path $root 'sdk\Engine\Runtime'
$toolchainFile = Join-Path $root 'sdk\rust-toolchain.toml'
if (Test-Path -LiteralPath $toolchainFile -PathType Leaf) {
    $channel = [regex]::Match(
        [System.IO.File]::ReadAllText($toolchainFile),
        '(?m)^\s*channel\s*=\s*"([^"]+)"').Groups[1].Value
    if ($channel) { $env:RUSTUP_TOOLCHAIN = $channel }
}

function Invoke-External {
    param([Parameter(Mandatory = $true)][string]$FilePath, [string[]]$Arguments = @())
    & $FilePath @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$FilePath exited with code $LASTEXITCODE"
    }
}

function Get-CMakeTools {
    $installer = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer"
    $vswhere = Join-Path $installer 'vswhere.exe'
    if (-not (Test-Path -LiteralPath $vswhere -PathType Leaf)) { throw 'Visual Studio Installer/vswhere.exe was not found.' }
    $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ($LASTEXITCODE -ne 0 -or -not $vs) { throw 'Visual Studio with the C++ x64 tools was not found.' }
    $cmakeDir = Join-Path $vs 'Common7\IDE\CommonExtensions\Microsoft\CMake'
    $cmake = Join-Path $cmakeDir 'CMake\bin\cmake.exe'
    $ctest = Join-Path $cmakeDir 'CMake\bin\ctest.exe'
    if (-not (Test-Path -LiteralPath $cmake -PathType Leaf)) { throw "CMake was not found in $cmakeDir" }
    if (-not (Test-Path -LiteralPath $ctest -PathType Leaf)) { throw "CTest was not found in $cmakeDir" }
    [pscustomobject]@{ Cmake = $cmake; Ctest = $ctest; Ninja = (Join-Path $cmakeDir 'Ninja\ninja.exe') }
}

function Invoke-Build {
    $target = Join-Path $root 'sdk\Build\rust'
    $env:CARGO_TARGET_DIR = $target
    $cargoArgs = @('build', '--locked', '--manifest-path', $manifest, '-p', 'gta6')
    switch ($Configuration) {
        'release' { $cargoArgs += '--release' }
        'diag' { $cargoArgs += @('--profile', 'diag', '--features', 'diagnostics') }
    }
    Write-Host "[1/3] GTA VI engine ($Configuration) -> $target"
    Invoke-External cargo $cargoArgs

    Write-Host '[2/3] Native GTA VI runtime'
    & (Join-Path $PSScriptRoot 'build_runtime.ps1') -Configuration $Configuration
    if (-not $?) { throw 'Native build failed.' }

    Write-Host '[3/3] Validate, stage and publish the game root'
    & (Join-Path $PSScriptRoot 'package.ps1') -Configuration $Configuration
    if (-not $?) { throw 'Packaging failed.' }
    & (Join-Path $PSScriptRoot 'package.ps1') -VerifyOnly
    if (-not $?) { throw 'Package verification failed.' }
    Write-Host "Build complete: $root\Launcher.exe"
}

function Invoke-Test {
    if (-not $SkipNativeTests) {
        $tools = Get-CMakeTools
        $nativeOut = Join-Path $root "sdk\Build\native\$Configuration"
        & (Join-Path $PSScriptRoot 'build_runtime.ps1') -Configuration $Configuration
        if (-not $?) { throw 'Native test build failed.' }
    }
    if (-not $SkipRustTests) {
        $env:CARGO_TARGET_DIR = Join-Path $root 'sdk\Build\rust\test'
        # The gta6-graphics suite has an intermittent parallel WARP crash on this
        # machine. Serial execution is the stable gate, not a hidden skip.
        $env:RUST_TEST_THREADS = '1'
        [string[]]$rustProfileArgs = @(switch ($Configuration) {
            'release' { '--release' }
            'diag' { '--profile'; 'diag'; '--features'; 'diagnostics' }
            default { }
        })
        Write-Host "[1/3] Rust workspace tests ($Configuration, GPU serial)"
        $testArgs = @('test', '--workspace', '--locked', '--manifest-path', $manifest) + $rustProfileArgs + @('--', '--test-threads=1')
        Invoke-External cargo $testArgs
        if (-not $SkipLint) {
            Write-Host "[2/3] Clippy ($Configuration), warnings denied"
            $clippyArgs = @('clippy', '--workspace', '--all-targets', '--locked', '--manifest-path', $manifest) + $rustProfileArgs + @('--', '-D', 'warnings')
            Invoke-External cargo $clippyArgs
        }
    }
    if (-not $SkipNativeTests) {
        $cfg = if ($Configuration -eq 'debug') { 'Debug' } else { 'RelWithDebInfo' }
        Write-Host '[3/3] Native CTest'
        Invoke-External $tools.Ctest @('--test-dir', $nativeOut, '-C', $cfg, '--output-on-failure')
    }
    Write-Host 'All requested test gates passed.'
}

function Invoke-Doctor {
    Write-Host "Workspace : $root"
    Write-Host "Rust      : $(& rustc --version)"
    Write-Host "Cargo     : $(& cargo --version)"
    $expected = '1.98.1'
    if ((& rustc --version) -notmatch [regex]::Escape($expected)) {
        Write-Warning "Expected Rust $expected from rust-toolchain.toml."
    }
    try {
        $tools = Get-CMakeTools
        Write-Host "CMake     : $(& $tools.Cmake --version | Select-Object -First 1)"
        $ninjaStatus = if (Test-Path -LiteralPath $tools.Ninja -PathType Leaf) { "available" } else { "missing; cl.exe fallback will be used" }
        Write-Host "Ninja     : $ninjaStatus"
    } catch {
        Write-Warning $_.Exception.Message
    }
    Write-Host "Python    : $(& python --version)"
    $nvidiaSmi = Get-Command nvidia-smi -ErrorAction SilentlyContinue
    if ($nvidiaSmi) {
        Write-Host "GPU       : $(& nvidia-smi --query-gpu=name,driver_version,memory.total --format=csv,noheader)"
    } else {
        Write-Warning 'nvidia-smi not found; GPU/VRAM sampling will be unavailable in Profile.'
    }
    Write-Host 'Game      : GTA6.exe, Launcher.exe, cfg\, content\, cache\, saves\, logs\'
    Write-Host 'Engine    : sdk\Engine\, sdk\ThirdParty\, sdk\Tools\, sdk\Docs\'
    Write-Host 'Generated : sdk\Build\'
}

switch ($Command) {
    'help' {
        Write-Host @'
GTA VI workspace (development)
  Launcher.exe --maintenance              Rebuild, install or prewarm shaders
  sdk\Tools\Build\workspace.ps1 build    Build, stage, publish and verify GTA6
  sdk\Tools\Build\workspace.ps1 test     Rust tests + Clippy + native CTest
  sdk\Tools\Build\workspace.ps1 doctor   Inspect toolchain and GPU
  sdk\Tools\Build\workspace.ps1 verify   Verify hashes against build-info.json

Profiles: baseline, relay, late-wide, card-buffers, optimized, inplace
Only baseline is canonical. Every other profile is an opt-in experiment.
'@
    }
    'doctor' { Invoke-Doctor }
    'build' { Invoke-Build }
    'test' { Invoke-Test }
    'play' {
        & (Join-Path $PSScriptRoot 'play.ps1') -Game $Game -Configuration $Configuration -Profile $Profile
    }
    'profile' {
        & (Join-Path $PSScriptRoot 'profile.ps1') -Game $Game -Configuration $Configuration -Profile $Profile `
            -CompareProfile $CompareProfile -Scenario $Scenario -Seconds $Seconds -WarmupSeconds $WarmupSeconds -Pairs $Pairs -DryRun:$DryRun
    }
    'profiles' {
        . (Join-Path $PSScriptRoot 'profiles.ps1')
        foreach ($name in Get-GTA6ProfileNames) {
            $item = Get-GTA6Profile -Name $name
            Write-Host ("{0,-14} {1}" -f $name, $item.Description)
        }
    }
    'verify' { & (Join-Path $PSScriptRoot 'package.ps1') -VerifyOnly }
}

$code = if (Test-Path variable:global:LASTEXITCODE) { [int]$global:LASTEXITCODE } else { 0 }
exit $code
