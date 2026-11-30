# Resolves the pinned OptiScaler runtime without adding third-party binaries to
# the source repository. A valid cache is reused; otherwise the official release
# archive is downloaded, verified and extracted with Windows' bundled libarchive.
function Get-OptiScalerDefinition {
    param([Parameter(Mandatory = $true)][string]$SourcePath)
    if (-not (Test-Path -LiteralPath $SourcePath -PathType Leaf)) {
        throw "Missing OptiScaler source definition: $SourcePath"
    }
    $definition = Get-Content -LiteralPath $SourcePath -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($definition.schemaVersion -ne 1 -or $definition.id -ne 'optiscaler') {
        throw 'Unsupported OptiScaler source definition.'
    }
    if ([string]::IsNullOrWhiteSpace([string]$definition.version) -or
        [string]::IsNullOrWhiteSpace([string]$definition.release) -or
        [string]$definition.archive.fileName -notmatch '^[A-Za-z0-9_.-]+$' -or
        [string]$definition.archive.sha256 -notmatch '^[0-9a-fA-F]{64}$') {
        throw 'OptiScaler source definition has invalid release metadata.'
    }
    $uri = [Uri]$definition.archive.url
    if ($uri.Scheme -ne 'https' -or $uri.Host -ne 'github.com' -or
        $uri.AbsolutePath -notmatch '^/optiscaler/OptiScaler/releases/download/v0\.9\.5/') {
        throw 'OptiScaler runtime must come from the pinned official GitHub release.'
    }
    $files = @($definition.files)
    if ($files.Count -eq 0) { throw 'OptiScaler source definition contains no files.' }
    $seen = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($file in $files) {
        $relative = [string]$file.path
        if ($relative -notmatch '^[A-Za-z0-9_. -]+(/[A-Za-z0-9_. -]+)*$' -or
            $relative.Split('/') -contains '..' -or
            [string]$file.sha256 -notmatch '^[0-9a-fA-F]{64}$' -or
            -not $seen.Add($relative)) {
            throw "Invalid or duplicate OptiScaler source file: $relative"
        }
    }
    $definition
}

function Get-OptiScalerArtifactPaths {
    param([Parameter(Mandatory = $true)][object]$Definition)
    $runtime = @($Definition.files | Where-Object {
        -not ([string]$_.path).StartsWith('Licenses/', [StringComparison]::OrdinalIgnoreCase)
    } | ForEach-Object { ([string]$_.path).Replace('/', '\') })
    $licenses = @($Definition.files | Where-Object {
        ([string]$_.path).StartsWith('Licenses/', [StringComparison]::OrdinalIgnoreCase)
    } | ForEach-Object { ([string]$_.path).Replace('/', '\') })
    @($runtime + 'OptiScaler.ini' + $licenses)
}

function Test-OptiScalerFileSet {
    param(
        [Parameter(Mandatory = $true)][string]$Directory,
        [Parameter(Mandatory = $true)][object]$Definition
    )
    foreach ($file in @($Definition.files)) {
        $path = Join-Path $Directory ([string]$file.path).Replace('/', '\')
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return $false }
        if ((Get-Item -LiteralPath $path).Length -eq 0) { return $false }
        $actual = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -ne ([string]$file.sha256).ToLowerInvariant()) { return $false }
    }
    $true
}

function Resolve-OptiScalerInputs {
    param(
        [Parameter(Mandatory = $true)][object]$Definition,
        [Parameter(Mandatory = $true)][string]$Root,
        [string]$RuntimeDirectory
    )
    $explicitDirectory = -not [string]::IsNullOrWhiteSpace($RuntimeDirectory)
    $cacheRoot = Join-Path $Root 'cache\optiscaler'
    if ($explicitDirectory) {
        $runtimeDirectory = [System.IO.Path]::GetFullPath($RuntimeDirectory)
    } else {
        $runtimeDirectory = Join-Path $cacheRoot ([string]$Definition.release)
    }
    if (-not (Test-OptiScalerFileSet -Directory $runtimeDirectory -Definition $Definition)) {
        if ($explicitDirectory) {
            throw "OptiScaler runtime does not match the pinned release: $runtimeDirectory"
        }
        New-Item -ItemType Directory -Force -Path $cacheRoot, $runtimeDirectory | Out-Null
        $archivePath = Join-Path $cacheRoot ([string]$Definition.archive.fileName)
        $archiveValid = Test-Path -LiteralPath $archivePath -PathType Leaf
        if ($archiveValid) {
            $archiveHash = (Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash.ToLowerInvariant()
            $archiveValid = $archiveHash -eq ([string]$Definition.archive.sha256).ToLowerInvariant()
        }
        if (-not $archiveValid) {
            $partialPath = Join-Path $cacheRoot ('.' + [string]$Definition.archive.fileName + '.partial')
            Write-Host "Downloading pinned OptiScaler $($Definition.version)"
            Invoke-WebRequest -Uri ([string]$Definition.archive.url) -OutFile $partialPath
            $partialHash = (Get-FileHash -LiteralPath $partialPath -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($partialHash -ne ([string]$Definition.archive.sha256).ToLowerInvariant()) {
                throw "Downloaded OptiScaler archive hash mismatch: $partialPath"
            }
            Move-Item -LiteralPath $partialPath -Destination $archivePath -Force
        }
        $tar = Join-Path $env:SystemRoot 'System32\tar.exe'
        if (-not (Test-Path -LiteralPath $tar -PathType Leaf)) {
            throw "Windows libarchive is required to extract OptiScaler: $tar"
        }
        & $tar -xf $archivePath -C $runtimeDirectory
        if ($LASTEXITCODE -ne 0) { throw "OptiScaler extraction failed with code $LASTEXITCODE" }
        if (-not (Test-OptiScalerFileSet -Directory $runtimeDirectory -Definition $Definition)) {
            throw "Extracted OptiScaler runtime does not match the pinned release: $runtimeDirectory"
        }
    }

    $inputs = [ordered]@{}
    foreach ($file in @($Definition.files)) {
        $relative = ([string]$file.path).Replace('/', '\')
        $inputs[$relative] = Join-Path $runtimeDirectory $relative
    }
    $profile = Join-Path $PSScriptRoot 'optiscaler\OptiScaler.ini'
    if (-not (Test-Path -LiteralPath $profile -PathType Leaf)) {
        throw "Missing controlled OptiScaler profile: $profile"
    }
    $inputs['OptiScaler.ini'] = $profile
    $inputs
}
