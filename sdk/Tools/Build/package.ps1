# Validates and packages the runtime binaries and the pinned OptiScaler PC
# provider. A complete verified copy is prepared before GTA6 is touched;
# publication keeps the previous package as a rollback directory instead of
# overwriting artifacts one at a time.
param(
    [ValidateSet('debug', 'release', 'diag')][string]$Configuration = 'release',
    [string]$RustExecutable,
    [string]$NativeDirectory,
    [string]$StagingDirectory,
    [string]$OptiScalerDirectory,
    [switch]$NoPublish,
    [switch]$VerifyOnly
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
. (Join-Path $PSScriptRoot 'runtime.ps1')
. (Join-Path $PSScriptRoot 'apply-icon.ps1')
. (Join-Path $PSScriptRoot 'optiscaler.ps1')
$root = Split-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) -Parent
$optiscalerSourcePath = Join-Path $PSScriptRoot 'optiscaler\source.json'
$optiscalerDefinition = Get-OptiScalerDefinition -SourcePath $optiscalerSourcePath
$optiscalerArtifacts = @(Get-OptiScalerArtifactPaths -Definition $optiscalerDefinition)
$toolchainFile = Join-Path $root 'sdk\rust-toolchain.toml'
if (Test-Path -LiteralPath $toolchainFile -PathType Leaf) {
    $channel = [regex]::Match(
        [System.IO.File]::ReadAllText($toolchainFile),
        '(?m)^\s*channel\s*=\s*"([^"]+)"').Groups[1].Value
    if ($channel) { $env:RUSTUP_TOOLCHAIN = $channel }
}
$dist = $root
$runtimeArtifacts = @(
    'GTA6.exe',
    'Launcher.exe'
) + $optiscalerArtifacts + @(
    'licenses\GPL-3.0.txt',
    'licenses\MIT.txt'
)

function Get-PeMachine {
    param([Parameter(Mandatory = $true)][string]$Path)
    $stream = [System.IO.File]::OpenRead($Path)
    try {
        $reader = [System.IO.BinaryReader]::new($stream)
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw "Not a PE file: $Path" }
        $stream.Position = 0x3C
        $pe = $reader.ReadUInt32()
        $stream.Position = $pe
        if ($reader.ReadUInt32() -ne 0x00004550) { throw "Invalid PE signature: $Path" }
        return '0x{0:X4}' -f $reader.ReadUInt16()
    } finally {
        $stream.Dispose()
    }
}

function Get-PeSubsystem {
    param([Parameter(Mandatory = $true)][string]$Path)
    $stream = [System.IO.File]::OpenRead($Path)
    try {
        $reader = [System.IO.BinaryReader]::new($stream)
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw "Not a PE file: $Path" }
        $stream.Position = 0x3C
        $pe = $reader.ReadUInt32()
        $stream.Position = $pe
        if ($reader.ReadUInt32() -ne 0x00004550) { throw "Invalid PE signature: $Path" }
        # IMAGE_OPTIONAL_HEADER64.Subsystem is at byte offset 68.
        $stream.Position = $pe + 24 + 68
        return $reader.ReadUInt16()
    } finally {
        $stream.Dispose()
    }
}

function Get-ArtifactRecord {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$RelativePath)
    $isPe = $RelativePath.EndsWith('.exe', [System.StringComparison]::OrdinalIgnoreCase) -or
        $RelativePath.EndsWith('.dll', [System.StringComparison]::OrdinalIgnoreCase)
    $machine = if ($isPe) { Get-PeMachine $Path } else { $null }
    if ($null -ne $machine -and $machine -ne '0x8664') {
        throw "Build input is not x64: $Path ($machine)"
    }
    $hash = Get-FileHash -LiteralPath $Path -Algorithm SHA256
    [ordered]@{
        path = $RelativePath
        bytes = (Get-Item -LiteralPath $Path).Length
        sha256 = $hash.Hash.ToLowerInvariant()
        peMachine = $machine
    }
}

function Assert-PackageRoot {
    param([Parameter(Mandatory = $true)][string]$Root)
    $full = Resolve-FullPath $Root
    $canonical = Get-CanonicalPath $full
    if (-not $canonical.Equals($full, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Package root resolves through a link or junction: $full -> $canonical"
    }
    $item = Get-Item -LiteralPath $full -Force
    if (($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
        throw "Package root is a reparse point: $full"
    }
}

function Get-PackageFiles {
    param([Parameter(Mandatory = $true)][string]$Root)
    if (-not (Test-Path -LiteralPath $Root)) { return @() }
    Assert-PackageRoot $Root
    $prefix = $Root.TrimEnd('\') + '\'
    $files = [System.Collections.Generic.List[string]]::new()
    $directories = [System.Collections.Generic.Stack[string]]::new()
    $directories.Push($Root)
    while ($directories.Count -gt 0) {
        $directory = $directories.Pop()
        foreach ($item in Get-ChildItem -LiteralPath $directory -Force) {
            if (($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
                throw "Reparse point in package directory; refusing publication or verification: $($item.FullName)"
            }
            if ($item.PSIsContainer) {
                $directories.Push($item.FullName)
            } else {
                $files.Add($item.FullName.Substring($prefix.Length))
            }
        }
    }
    $files
}

function Assert-ClosedArtifactSet {
    param(
        [Parameter(Mandatory = $true)][string]$Root,
        [Parameter(Mandatory = $true)][string[]]$Expected,
        [switch]$RequireAll
    )
    $expectedSet = [System.Collections.Generic.HashSet[string]]::new(
        [string[]]$Expected, [System.StringComparer]::OrdinalIgnoreCase)
    $actual = @(Get-PackageFiles -Root $Root)
    $unexpected = @($actual | Where-Object { -not $expectedSet.Contains($_) })
    if ($unexpected.Count -gt 0) {
        throw ("Unexpected files in package directory; refusing publication: " +
            [string]::Join(', ', @($unexpected | Sort-Object)))
    }
    if ($RequireAll) {
        $actualSet = [System.Collections.Generic.HashSet[string]]::new(
            [string[]]$actual, [System.StringComparer]::OrdinalIgnoreCase)
        $missing = @($Expected | Where-Object { -not $actualSet.Contains($_) } | Sort-Object)
        if ($missing.Count -gt 0) {
            throw ("Missing package files: " + [string]::Join(', ', $missing))
        }
    }
}

function Assert-PackageManifest {
    param([Parameter(Mandatory = $true)][object]$Manifest)
    if ($Manifest.schemaVersion -ne 1) { throw 'Unsupported or missing package schemaVersion.' }
    if ($Manifest.configuration -notin @('debug', 'release', 'diag')) {
        throw 'Package manifest has an invalid configuration.'
    }
    $created = [DateTime]::MinValue
    if (-not [DateTime]::TryParse(
            [string]$Manifest.createdUtc,
            [System.Globalization.CultureInfo]::InvariantCulture,
            [System.Globalization.DateTimeStyles]::RoundtripKind,
            [ref]$created)) {
        throw 'Package manifest has an invalid createdUtc value.'
    }
    if ([string]::IsNullOrWhiteSpace([string]$Manifest.rustc) -or
        [string]::IsNullOrWhiteSpace([string]$Manifest.cargo)) {
        throw 'Package manifest is missing its toolchain versions.'
    }
    $artifacts = @($Manifest.artifacts)
    if ($artifacts.Count -ne $runtimeArtifacts.Count) {
        throw "Package manifest must contain exactly $($runtimeArtifacts.Count) runtime artifacts."
    }
    $expected = [System.Collections.Generic.HashSet[string]]::new(
        [string[]]$runtimeArtifacts, [System.StringComparer]::OrdinalIgnoreCase)
    $seen = [System.Collections.Generic.HashSet[string]]::new(
        [System.StringComparer]::OrdinalIgnoreCase)
    foreach ($artifact in $artifacts) {
        $relative = [string]$artifact.path
        if (-not $expected.Contains($relative)) { throw "Unexpected package artifact: $relative" }
        if (-not $seen.Add($relative)) { throw "Duplicate package artifact: $relative" }
        if ([long]$artifact.bytes -le 0) { throw "Package artifact is empty: $relative" }
        if ([string]$artifact.sha256 -notmatch '^[0-9a-fA-F]{64}$') {
            throw "Package artifact has an invalid SHA-256: $relative"
        }
        if ($relative.EndsWith('.exe', [System.StringComparison]::OrdinalIgnoreCase) -or
            $relative.EndsWith('.dll', [System.StringComparison]::OrdinalIgnoreCase)) {
            if ($artifact.peMachine -ne '0x8664') { throw "Package is not x64: $relative" }
        } elseif ($null -ne $artifact.peMachine) {
            throw "Non-PE artifact unexpectedly declares peMachine: $relative"
        }
    }
    foreach ($required in $runtimeArtifacts) {
        if (-not $seen.Contains($required)) { throw "Missing package artifact in manifest: $required" }
    }
    $provider = $Manifest.optiscaler
    if ($null -eq $provider -or $provider.schemaVersion -ne 1 -or
        $provider.version -ne [string]$script:optiscalerDefinition.version -or
        $provider.release -ne [string]$script:optiscalerDefinition.release -or
        $provider.sourceUrl -ne [string]$script:optiscalerDefinition.archive.url -or
        $provider.archiveSha256 -ne [string]$script:optiscalerDefinition.archive.sha256) {
        throw 'Package manifest does not match the pinned OptiScaler release.'
    }
    $providerHashes = @{}
    foreach ($file in @($script:optiscalerDefinition.files)) {
        $providerHashes[([string]$file.path).Replace('/', '\')] = ([string]$file.sha256).ToLowerInvariant()
    }
    foreach ($artifact in $artifacts) {
        $relative = [string]$artifact.path
        if ($providerHashes.ContainsKey($relative) -and
            ([string]$artifact.sha256).ToLowerInvariant() -ne $providerHashes[$relative]) {
            throw "OptiScaler artifact does not match its pinned hash: $relative"
        }
    }
    $profileInput = [string]$Manifest.keyInputs.'tools\optiscaler\OptiScaler.ini'
    $profileArtifact = @($artifacts | Where-Object { [string]$_.path -eq 'OptiScaler.ini' })
    if ($profileInput -notmatch '^[0-9a-fA-F]{64}$' -or $profileArtifact.Count -ne 1 -or
        $profileInput.ToLowerInvariant() -ne ([string]$profileArtifact[0].sha256).ToLowerInvariant()) {
        throw 'Package OptiScaler profile does not match its controlled source input.'
    }
    if ($null -eq $Manifest.icon) { throw 'Package manifest is missing icon metadata.' }
    if ($Manifest.icon.schemaVersion -ne 1) { throw 'Package manifest has an invalid icon schemaVersion.' }
    if ([string]$Manifest.icon.sourceSha256 -notmatch '^[0-9a-fA-F]{64}$') {
        throw 'Package manifest has an invalid icon source hash.'
    }
    if ([string]$Manifest.icon.iconSha256 -notmatch '^[0-9a-fA-F]{64}$') {
        throw 'Package manifest has an invalid embedded icon hash.'
    }
    $sizes = @($Manifest.icon.sizes)
    if ([int]$Manifest.icon.entries -ne $sizes.Count -or
        ($sizes -join ',') -ne '16,24,32,48,64,128,256') {
        throw 'Package manifest has an invalid icon size list.'
    }
    $artworkHash = [string]$Manifest.keyInputs.'assets\GTA6-official-cover.jpg'
    if ($artworkHash -notmatch '^[0-9a-fA-F]{64}$') {
        throw 'Package manifest is missing the icon artwork hash.'
    }
    if ($artworkHash.ToLowerInvariant() -ne ([string]$Manifest.icon.sourceSha256).ToLowerInvariant()) {
        throw 'Package icon source hash does not match its key input.'
    }
}

function Assert-ManifestIcon {
    param(
        [Parameter(Mandatory = $true)][string]$Root,
        [Parameter(Mandatory = $true)][object]$Manifest
    )
    $actual = Get-ExecutableIconRecord -ExecutablePath (Join-Path $Root 'GTA6.exe')
    if ($actual.entries -ne [int]$Manifest.icon.entries -or
        ($actual.sizes -join ',') -ne (@($Manifest.icon.sizes) -join ',')) {
        throw 'Package icon size mismatch.'
    }
    if ($actual.iconSha256 -ne ([string]$Manifest.icon.iconSha256).ToLowerInvariant()) {
        throw 'Package icon hash mismatch.'
    }
}

function Assert-VerifiedPackage {
    param([Parameter(Mandatory = $true)][string]$Root)
    if (-not (Test-Path -LiteralPath $Root -PathType Container)) { throw "Missing package directory: $Root" }
    Assert-PackageRoot $Root
    $manifestPath = Join-Path $Root 'build-info.json'
    if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) { throw "Missing package manifest: $manifestPath" }
    $manifest = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
    Assert-PackageManifest $manifest
    $expected = [System.Collections.Generic.List[string]]::new()
    $expected.Add('build-info.json')
    foreach ($artifact in $manifest.artifacts) { $expected.Add([string]$artifact.path) }
    Assert-ClosedArtifactSet -Root $Root -Expected $expected.ToArray() -RequireAll
    foreach ($artifact in $manifest.artifacts) {
        $relative = [string]$artifact.path
        $path = Join-Path $Root $relative
        if ((Get-Item -LiteralPath $path).Length -ne [long]$artifact.bytes) { throw "Package size mismatch: $path" }
        $actual = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -ne ([string]$artifact.sha256).ToLowerInvariant()) { throw "Package hash mismatch: $path" }
        if ($null -ne $artifact.peMachine -and (Get-PeMachine $path) -ne '0x8664') {
            throw "Package is not x64: $path"
        }
        if ($relative -eq 'GTA6.exe' -and $manifest.configuration -ne 'diag' -and
            (Get-PeSubsystem $path) -ne 2) {
            throw "Delivered GTA6.exe is not a GUI-subsystem executable: $path"
        }
    }
    Assert-ManifestIcon -Root $Root -Manifest $manifest
    $manifest
}

function Assert-VerifiedRoot {
    param([Parameter(Mandatory = $true)][string]$Root)
    if (-not (Test-Path -LiteralPath $Root -PathType Container)) { throw "Missing game root: $Root" }
    Assert-PackageRoot $Root
    $manifestPath = Join-Path $Root 'build-info.json'
    if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) { throw "Missing package manifest: $manifestPath" }
    $manifest = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
    Assert-PackageManifest $manifest
    foreach ($artifact in $manifest.artifacts) {
        $relative = [string]$artifact.path
        $path = Join-Path $Root $relative
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing game artifact: $path" }
        if ((Get-Item -LiteralPath $path).Length -ne [long]$artifact.bytes) { throw "Package size mismatch: $path" }
        $actual = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -ne ([string]$artifact.sha256).ToLowerInvariant()) { throw "Package hash mismatch: $path" }
        if ($null -ne $artifact.peMachine -and (Get-PeMachine $path) -ne '0x8664') {
            throw "Package is not x64: $path"
        }
        if ($relative -eq 'GTA6.exe' -and $manifest.configuration -ne 'diag' -and
            (Get-PeSubsystem $path) -ne 2) {
            throw "Delivered GTA6.exe is not a GUI-subsystem executable: $path"
        }
    }
    Assert-ManifestIcon -Root $Root -Manifest $manifest
    $manifest
}

if ($VerifyOnly) {
    $manifest = Assert-VerifiedRoot $dist
    Write-Host "Package verified: $($manifest.artifacts.Count) artifacts, configuration $($manifest.configuration)."
    $global:LASTEXITCODE = 0
    return
}

$profileDir = if ($Configuration -eq 'diag') { 'diag' } else { $Configuration }
if ([string]::IsNullOrWhiteSpace($RustExecutable)) {
    $RustExecutable = Join-Path $root "sdk\Build\rust\$profileDir\GTA6.exe"
}
if ([string]::IsNullOrWhiteSpace($NativeDirectory)) {
    $NativeDirectory = Join-Path $root "sdk\Build\native\$Configuration"
}
if ([string]::IsNullOrWhiteSpace($StagingDirectory)) {
    $StagingDirectory = Join-Path $root "sdk\Build\package\$Configuration"
}

$inputs = [ordered]@{
    'GTA6.exe' = $RustExecutable
    'Launcher.exe' = Join-Path $NativeDirectory 'Launcher.exe'
}
$optiscalerInputs = Resolve-OptiScalerInputs -Definition $optiscalerDefinition `
    -Root $root -RuntimeDirectory $OptiScalerDirectory
foreach ($entry in $optiscalerInputs.GetEnumerator()) { $inputs[$entry.Key] = $entry.Value }
foreach ($entry in $inputs.GetEnumerator()) {
    if (-not (Test-Path -LiteralPath $entry.Value -PathType Leaf)) { throw "Missing build input: $($entry.Value)" }
    if ((Get-Item -LiteralPath $entry.Value).Length -eq 0) { throw "Empty build input: $($entry.Value)" }
    if ($entry.Key.EndsWith('.exe', [System.StringComparison]::OrdinalIgnoreCase) -or
        $entry.Key.EndsWith('.dll', [System.StringComparison]::OrdinalIgnoreCase)) {
        $machine = Get-PeMachine $entry.Value
        if ($machine -ne '0x8664') { throw "Build input is not x64: $($entry.Value) ($machine)" }
    }
}

$stagingFull = Get-CanonicalPath $StagingDirectory
$distFull = Get-CanonicalPath $dist
if ($stagingFull.Equals($distFull, [System.StringComparison]::OrdinalIgnoreCase) -or
    $distFull.StartsWith($stagingFull + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
    throw 'Staging must be a dedicated directory, not the game root or one of its parents.'
}
$expectedStaging = [System.Collections.Generic.List[string]]::new()
foreach ($relative in $runtimeArtifacts) { $expectedStaging.Add($relative) }
$expectedStaging.Add('build-info.json')
Assert-ClosedArtifactSet -Root $StagingDirectory -Expected $expectedStaging.ToArray()

New-Item -ItemType Directory -Force -Path $StagingDirectory | Out-Null
$artifacts = [System.Collections.Generic.List[object]]::new()
$iconRecord = $null
foreach ($entry in $inputs.GetEnumerator()) {
    $destination = Join-Path $StagingDirectory $entry.Key
    New-Item -ItemType Directory -Force -Path (Split-Path $destination -Parent) | Out-Null
    Copy-Item -LiteralPath $entry.Value -Destination $destination -Force
    if ($entry.Key -eq 'GTA6.exe') {
        $iconRecord = Set-ExecutableIcon -ExecutablePath $destination `
            -ImagePath (Join-Path $root 'assets\GTA6-official-cover.jpg')
    }
    $artifacts.Add((Get-ArtifactRecord -Path $destination -RelativePath $entry.Key))
}
if ($null -eq $iconRecord) { throw 'The game executable did not receive its icon.' }

$licenseDir = Join-Path $StagingDirectory 'licenses'
New-Item -ItemType Directory -Force -Path $licenseDir | Out-Null
$licenseInputs = [ordered]@{
    'licenses\GPL-3.0.txt' = Join-Path $root 'sdk\Engine\LICENSE.md'
    'licenses\MIT.txt' = Join-Path $root 'sdk\ThirdParty\TaskQueue\LICENSE'
}
foreach ($entry in $licenseInputs.GetEnumerator()) {
    if (-not (Test-Path -LiteralPath $entry.Value -PathType Leaf)) { throw "Missing license input: $($entry.Value)" }
    $destination = Join-Path $StagingDirectory $entry.Key
    Copy-Item -LiteralPath $entry.Value -Destination $destination -Force
    $hash = (Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash.ToLowerInvariant()
    $artifacts.Add([ordered]@{ path = $entry.Key; bytes = (Get-Item $destination).Length; sha256 = $hash; peMachine = $null })
}

$keyInputs = [ordered]@{
    'assets\GTA6-official-cover.jpg' = Join-Path $root 'assets\GTA6-official-cover.jpg'
    'tools\apply-icon.ps1' = Join-Path $PSScriptRoot 'apply-icon.ps1'
    'tools\optiscaler.ps1' = Join-Path $PSScriptRoot 'optiscaler.ps1'
    'tools\optiscaler\source.json' = $optiscalerSourcePath
    'tools\optiscaler\OptiScaler.ini' = Join-Path $PSScriptRoot 'optiscaler\OptiScaler.ini'
    'rust-toolchain.toml' = Join-Path $root 'sdk\rust-toolchain.toml'
    'engine.lock' = Join-Path $root 'sdk\Engine\Cargo.lock'
    'engine.manifest' = Join-Path $root 'sdk\Engine\Cargo.toml'
    'native.manifest' = Join-Path $root 'sdk\Engine\Runtime\CMakeLists.txt'
    'native.launcher' = Join-Path $root 'sdk\Engine\Runtime\launcher\main.cpp'
    'engine.entry' = Join-Path $root 'sdk\Engine\Main\src\main.rs'
    'engine.exit' = Join-Path $root 'sdk\Engine\Main\src\run.rs'
    'engine.kernel-exit' = Join-Path $root 'sdk\Engine\Modules\Platform\src\modules\kernel.rs'
    'engine.thread-cleanup' = Join-Path $root 'sdk\Engine\Modules\Loader\src\threads.rs'
    'tools\build-for-install.ps1' = Join-Path $PSScriptRoot 'build-for-install.ps1'
    'tools\build_runtime.ps1' = Join-Path $PSScriptRoot 'build_runtime.ps1'
    'tools\package.ps1' = Join-Path $PSScriptRoot 'package.ps1'
    'tools\play.ps1' = Join-Path $PSScriptRoot 'play.ps1'
    'tools\profile.ps1' = Join-Path $PSScriptRoot 'profile.ps1'
    'tools\runtime.ps1' = Join-Path $PSScriptRoot 'runtime.ps1'
    'tools\workspace.ps1' = Join-Path $PSScriptRoot 'workspace.ps1'
}
$inputHashes = [ordered]@{}
foreach ($entry in $keyInputs.GetEnumerator()) {
    if (-not (Test-Path -LiteralPath $entry.Value -PathType Leaf)) {
        throw "Missing key input for the package manifest: $($entry.Value)"
    }
    $inputHashes[$entry.Key] = (Get-FileHash -LiteralPath $entry.Value -Algorithm SHA256).Hash.ToLowerInvariant()
}

$rustcVersion = (& rustc --version | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { throw "rustc --version exited with code $LASTEXITCODE" }
$cargoVersion = (& cargo --version | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { throw "cargo --version exited with code $LASTEXITCODE" }
$manifest = [ordered]@{
    schemaVersion = 1
    configuration = $Configuration
    createdUtc = [DateTime]::UtcNow.ToString('o')
    runtime = 'GTA VI engine and native runtime'
    icon = $iconRecord
    optiscaler = [ordered]@{
        schemaVersion = 1
        version = [string]$optiscalerDefinition.version
        release = [string]$optiscalerDefinition.release
        sourceUrl = [string]$optiscalerDefinition.archive.url
        archiveSha256 = ([string]$optiscalerDefinition.archive.sha256).ToLowerInvariant()
    }
    artifacts = $artifacts
    keyInputs = $inputHashes
    rustc = $rustcVersion
    cargo = $cargoVersion
}
$manifestPath = Join-Path $StagingDirectory 'build-info.json'
[System.IO.File]::WriteAllText(
    $manifestPath,
    ($manifest | ConvertTo-Json -Depth 6),
    [System.Text.UTF8Encoding]::new($false))
Assert-ClosedArtifactSet -Root $StagingDirectory -Expected $expectedStaging.ToArray() -RequireAll
$null = Assert-VerifiedPackage $StagingDirectory

if ($NoPublish) {
    Write-Host "Packaged $Configuration in $StagingDirectory (not published)."
    $global:LASTEXITCODE = 0
    return
}

$publishRoot = Join-Path $root 'sdk\Build\publication'
New-Item -ItemType Directory -Force -Path $publishRoot | Out-Null
$publishDirectory = Join-Path $publishRoot ("{0}-{1:yyyyMMdd-HHmmss}-{2}" -f $Configuration, [DateTime]::Now, [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $publishDirectory | Out-Null
foreach ($artifact in $artifacts) {
    $destination = Join-Path $publishDirectory ([string]$artifact.path)
    New-Item -ItemType Directory -Force -Path (Split-Path $destination -Parent) | Out-Null
    Copy-Item -LiteralPath (Join-Path $StagingDirectory ([string]$artifact.path)) -Destination $destination -Force
}
Copy-Item -LiteralPath $manifestPath -Destination (Join-Path $publishDirectory 'build-info.json') -Force
$null = Assert-VerifiedPackage $publishDirectory

# Keep the previous managed files, never the whole game root (it contains the
# user's configuration, saves and sources).
$backupRoot = Join-Path $root 'sdk\Build\publication-backups'
New-Item -ItemType Directory -Force -Path $backupRoot | Out-Null
$backupPath = Join-Path $backupRoot ("{0}-{1:yyyyMMdd-HHmmss}-{2}" -f $Configuration, [DateTime]::Now, [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $backupPath | Out-Null
$managed = [System.Collections.Generic.List[string]]::new()
$managed.Add('build-info.json')
foreach ($artifact in $artifacts) { $managed.Add([string]$artifact.path) }
foreach ($relative in $managed) {
    $existing = Join-Path $dist $relative
    if (-not (Test-Path -LiteralPath $existing -PathType Leaf)) { continue }
    $backup = Join-Path $backupPath $relative
    New-Item -ItemType Directory -Force -Path (Split-Path $backup -Parent) | Out-Null
    Copy-Item -LiteralPath $existing -Destination $backup -Force
}

$restore = {
    foreach ($relative in $managed) {
        $target = Join-Path $dist $relative
        $backup = Join-Path $backupPath $relative
        if (Test-Path -LiteralPath $backup -PathType Leaf) {
            Copy-Item -LiteralPath $backup -Destination $target -Force
        } elseif (Test-Path -LiteralPath $target -PathType Leaf) {
            Remove-Item -LiteralPath $target -Force
        }
    }
}
try {
    # Artifacts first, the manifest last: an interrupted publication leaves
    # the previous manifest naming files whose hashes no longer match, which
    # Verify refuses instead of silently accepting a mixed install.
    foreach ($artifact in $artifacts) {
        $relative = [string]$artifact.path
        $target = Join-Path $dist $relative
        New-Item -ItemType Directory -Force -Path (Split-Path $target -Parent) | Out-Null
        Copy-Item -LiteralPath (Join-Path $publishDirectory $relative) -Destination $target -Force
    }
    Copy-Item -LiteralPath (Join-Path $publishDirectory 'build-info.json') -Destination (Join-Path $dist 'build-info.json') -Force
    $null = Assert-VerifiedRoot $dist
} catch {
    try {
        & $restore
    } catch {
        throw ("Publication failed and restore failed: " + $_.Exception.Message + "; previous managed files remain at $backupPath")
    }
    throw
}
Write-Host "Packaged $Configuration in $StagingDirectory and published to the game root."
Write-Host "Previous managed files retained at $backupPath"
$global:LASTEXITCODE = 0
