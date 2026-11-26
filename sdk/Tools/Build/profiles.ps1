# GTA VI performance profiles are source-controlled, opt-in experiments.
# Unknown variables are rejected so a machine-specific setting cannot silently
# enter a benchmark run.
$script:GTA6ProfileAllowList = [System.Collections.Generic.HashSet[string]]::new(
    [string[]]@(
        'GTA6_RELAY',
        'GTA6_LATE_WAIT',
        'GTA6_LATE_WAIT_LISTS',
        'GTA6_LATE_WAIT_WRITES',
        'GTA6_WIDE_BACK',
        'GTA6_CARD_BUFFERS',
        'GTA6_CARD_BUFFERS_MIN_MB',
        'GTA6_CARD_BUFFERS_MB',
        'GTA6_WAVE_WIDE',
        'GTA6_SHADER_OPT',
        'GTA6_TEXTURE_GUARD',
        'GTA6_TEXTURE_ROOM_PERCENT',
        'GTA6_PIPELINE_WAIT_MS',
        'GTA6_POOL_NO_ASSERT',
        'GTA6_LOG',
        'GTA6_CONSOLE',
        'GTA6_FULLSCREEN',
        'GTA6_NO_FPS_LIMIT',
        'GTA6_INPLACE',
        'GTA6_INPLACE_MB',
        'GTA6_INPLACE_PROBE',
        'GTA6_INPLACE_PROBE_MB',
        'GTA6_LATE_WAITS',
        'GTA6_JOIN_COPIES',
        'GTA6_CARD_REHASH_RUNS',
        'GTA6_TEXTURE_NO_WAIT',
        'GTA6_AMBIENT',
        'GTA6_AMBIENT_TINT',
        'GTA6_AMBIENT_SHADE',
        'GTA6_AMBIENT_FILE',
        'GTA6_HOIST_CLAMPS',
        'GTA6_ASYNC_SUBMIT',
        'GTA6_SHADER_BUILD_OF',
        'GTA6_PRESENT_TARGET',
        'GTA6_HAIR',
        'GTA6_RAYS',
        'GTA6_ALWAYS_COPY',
        'GTA6_SHADER_PATCH',
        'GTA6_SHADER_SWAP',
        'GTA6_GPU_TIMING'
    ),
    [System.StringComparer]::OrdinalIgnoreCase
)

$script:GTA6RuntimeAllowList = [System.Collections.Generic.HashSet[string]]::new(
    [string[]]@(
        'GTA6_CONFIG',
        'GTA6_CACHE_DIR',
        'GTA6_DATA_DIR',
        'GTA6_GAME_DIR'
    ),
    [System.StringComparer]::OrdinalIgnoreCase
)

function Get-GTA6ProfilesRoot {
    Join-Path (Split-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) -Parent) 'cfg\profiles'
}

function Get-GTA6Profile {
    param([Parameter(Mandatory = $true)][string]$Name)

    if ($Name -notmatch '^[A-Za-z0-9][A-Za-z0-9_.-]*$') {
        throw "Invalid GTA VI profile name '$Name'."
    }
    $path = Join-Path (Get-GTA6ProfilesRoot) "$Name.json"
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "Unknown GTA VI profile '$Name'. Available: $((Get-GTA6ProfileNames) -join ', ')"
    }
    $profile = Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
    if ($null -eq $profile.environment) {
        throw "Profile '$Name' has no environment table."
    }
    $environment = [ordered]@{}
    foreach ($property in $profile.environment.PSObject.Properties) {
        if (-not $script:GTA6ProfileAllowList.Contains($property.Name)) {
            throw "Profile '$Name' uses forbidden variable '$($property.Name)'."
        }
        $environment[$property.Name] = [string]$property.Value
    }
    [pscustomobject]@{
        Name = $Name
        Description = [string]$profile.description
        Environment = $environment
        Path = $path
    }
}

function Get-GTA6ProfileNames {
    [System.IO.Directory]::GetFiles((Get-GTA6ProfilesRoot), '*.json') |
        ForEach-Object { [System.IO.Path]::GetFileNameWithoutExtension($_) } |
        Sort-Object
}

function Set-GTA6ProfileEnvironment {
    param([Parameter(Mandatory = $true)][string]$Name)

    $profile = Get-GTA6Profile -Name $Name
    # Keep declared runtime paths/config, but remove every diagnostic or
    # machine-specific switch. GPU timing is removed, not set to 0: the engine
    # tests for presence and it changes the late-submission path.
    Get-ChildItem Env: |
        Where-Object {
            $_.Name.StartsWith('GTA6_', [System.StringComparison]::OrdinalIgnoreCase) -and
            -not $script:GTA6RuntimeAllowList.Contains($_.Name)
        } |
        ForEach-Object { Remove-Item -LiteralPath "Env:$($_.Name)" -ErrorAction Stop }
    foreach ($entry in $profile.Environment.GetEnumerator()) {
        Set-Item -LiteralPath "Env:$($entry.Key)" -Value $entry.Value
    }
    # Logging verbosity is also part of the benchmark environment. GTA6_LOG
    # was removed above; fix its fallback instead of inheriting RUST_LOG.
    $env:RUST_LOG = 'info'
    $profile
}
