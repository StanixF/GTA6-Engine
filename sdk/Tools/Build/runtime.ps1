# Shared Windows path and process-safety helpers for Play and Profile.
$script:GTA6WorkspaceRoot = Split-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) -Parent
# Game-derived data may live beside the game binaries; only the developer
# sources under sdk\ must stay free of it.
$script:GTA6SourceRoot = Join-Path $script:GTA6WorkspaceRoot 'sdk'

if (-not ('GTA6FileSystem' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

public static class GTA6FileSystem
{
    [DllImport("kernel32.dll", EntryPoint = "CreateFileW", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateFile(string path, uint access, uint share, IntPtr security,
        uint disposition, uint flags, IntPtr template);

    [DllImport("kernel32.dll", EntryPoint = "GetFinalPathNameByHandleW", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern uint GetFinalPathNameByHandle(IntPtr handle, StringBuilder path, uint size, uint flags);

    [DllImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool CloseHandle(IntPtr handle);

    public static string GetFinalPath(string path)
    {
        const uint OPEN_EXISTING = 3;
        const uint FILE_SHARE_READ_WRITE_DELETE = 7;
        const uint FILE_FLAG_BACKUP_SEMANTICS = 0x02000000;
        IntPtr handle = CreateFile(path, 0, FILE_SHARE_READ_WRITE_DELETE, IntPtr.Zero,
            OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, IntPtr.Zero);
        if (handle == new IntPtr(-1))
            throw new IOException("Cannot open path to resolve links: " + path,
                new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error()));
        try
        {
            var buffer = new StringBuilder(32768);
            uint length = GetFinalPathNameByHandle(handle, buffer, (uint)buffer.Capacity, 0);
            if (length == 0 || length >= buffer.Capacity)
                throw new IOException("Cannot resolve final path: " + path,
                    new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error()));
            string value = buffer.ToString(0, (int)length);
            if (value.StartsWith(@"\\?\UNC\", StringComparison.OrdinalIgnoreCase))
                return @"\\" + value.Substring(8);
            if (value.StartsWith(@"\\?\", StringComparison.OrdinalIgnoreCase))
                return value.Substring(4);
            return value;
        }
        finally
        {
            CloseHandle(handle);
        }
    }
}
'@
}

function Resolve-FullPath {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [string]$Base = $script:GTA6WorkspaceRoot
    )
    if ([System.IO.Path]::IsPathRooted($Path)) {
        return [System.IO.Path]::GetFullPath($Path)
    }
    [System.IO.Path]::GetFullPath((Join-Path $Base $Path))
}

function Get-CanonicalPath {
    param([Parameter(Mandatory = $true)][string]$Path)
    $full = Resolve-FullPath $Path
    $probe = $full
    $suffix = [System.Collections.Generic.List[string]]::new()
    while (-not (Test-Path -LiteralPath $probe)) {
        $parent = Split-Path $probe -Parent
        if ([string]::IsNullOrEmpty($parent) -or
            $parent.Equals($probe, [System.StringComparison]::OrdinalIgnoreCase)) {
            break
        }
        $suffix.Insert(0, (Split-Path $probe -Leaf))
        $probe = $parent
    }
    if (Test-Path -LiteralPath $probe) {
        # Resolve-Path does not dereference junctions on PowerShell 5.1.
        # A handle-based final path does, including a junction in an ancestor
        # of a not-yet-created output directory.
        $full = [GTA6FileSystem]::GetFinalPath($probe)
        foreach ($part in $suffix) { $full = Join-Path $full $part }
    }
    [System.IO.Path]::GetFullPath($full)
}

function Assert-OutsideWorkspace {
    param([Parameter(Mandatory = $true)][string]$Path)
    $full = Get-CanonicalPath $Path
    $workspace = Get-CanonicalPath $script:GTA6SourceRoot
    if ($full.Equals($workspace, [System.StringComparison]::OrdinalIgnoreCase) -or
        $full.StartsWith($workspace + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing runtime output inside the source tree: $full"
    }
    $full
}

function Resolve-GTA6Config {
    param([string]$Config, [Parameter(Mandatory = $true)][string]$Executable)
    if ([string]::IsNullOrWhiteSpace($Config)) {
        $inheritedConfig = [Environment]::GetEnvironmentVariable('GTA6_CONFIG', 'Process')
        if ($null -ne $inheritedConfig) {
            $Config = $inheritedConfig
            if ([string]::IsNullOrWhiteSpace($Config)) {
                throw 'GTA6_CONFIG is present but empty.'
            }
        }
    }
    if ([string]::IsNullOrWhiteSpace($Config)) {
        # The game launcher starts the engine beside itself. Honour the
        # installed game's cfg\GTA6.toml instead of hiding it with defaults.
        $candidate = Join-Path (Split-Path $Executable -Parent) 'cfg\GTA6.toml'
        if (Test-Path -LiteralPath $candidate -PathType Leaf) { $Config = $candidate }
    }
    if ([string]::IsNullOrWhiteSpace($Config)) { return $null }
    $Config = Resolve-FullPath $Config
    if (-not (Test-Path -LiteralPath $Config -PathType Leaf)) {
        throw "Config file not found: $Config"
    }
    $Config
}

function Read-GTA6Utf8File {
    param([Parameter(Mandatory = $true)][string]$Path)
    # PowerShell 5.1's Get-Content default is ANSI. Runtime paths are UTF-8
    # without a BOM, so decode them explicitly and reject corrupt input.
    $encoding = [System.Text.UTF8Encoding]::new($false, $true)
    [System.IO.File]::ReadAllText((Resolve-FullPath $Path), $encoding)
}

function Stop-ProcessTree {
    param([Parameter(Mandatory = $true)][int]$ProcessId)
    $taskkill = Get-Command taskkill.exe -ErrorAction SilentlyContinue
    $diagnostic = if ($taskkill) {
        & $taskkill.Source /PID $ProcessId /T /F 2>&1 | Out-String
    } else {
        'taskkill.exe is unavailable.'
    }
    $taskkillFailed = -not $taskkill -or $LASTEXITCODE -ne 0
    if (-not $taskkillFailed) { return }

    $process = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
    if ($null -eq $process) { return }
    if ($process.ProcessName -ine 'Launcher') {
        throw ("Process-tree termination failed for a non-supervisor process: " + $diagnostic.Trim())
    }
    # Launcher.exe owns a kill-on-close Job Object. If taskkill cannot
    # enumerate the tree, ending the supervisor closes that job and kills every member.
    try {
        Stop-Process -Id $ProcessId -Force -ErrorAction Stop
        $null = $process.WaitForExit(5000)
    } catch {
        if ($null -eq (Get-Process -Id $ProcessId -ErrorAction SilentlyContinue)) { return }
        throw ("Process-tree termination failed: " + $diagnostic.Trim() + ' ' + $_.Exception.Message)
    }
    if (-not $process.HasExited) {
        throw ("The native supervisor did not stop: " + $diagnostic.Trim())
    }
    Write-Warning 'taskkill failed; the native supervisor was stopped so its Job Object closed.'
}
