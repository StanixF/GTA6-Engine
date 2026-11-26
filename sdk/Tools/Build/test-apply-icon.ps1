param(
    [string]$Executable = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'Build\rust\release\GTA6.exe'),
    [string]$Artwork = (Join-Path (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))) 'assets\GTA6-official-cover.jpg')
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'apply-icon.ps1')

if (-not ('Gta6IconLanguageProbe' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public static class Gta6IconLanguageProbe
{
    private const ushort English = 1033;
    private const ushort French = 1036;
    private const uint DataFile = 0x2;
    private delegate bool EnumLanguages(IntPtr module, IntPtr type, IntPtr name,
        ushort language, IntPtr param);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr LoadLibraryExW(string path, IntPtr file, uint flags);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern bool FreeLibrary(IntPtr library);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern IntPtr FindResourceExW(IntPtr library, IntPtr type, IntPtr name, ushort language);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern IntPtr LoadResource(IntPtr library, IntPtr resource);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern IntPtr LockResource(IntPtr resource);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern uint SizeofResource(IntPtr library, IntPtr resource);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern bool EnumResourceLanguagesW(IntPtr library, IntPtr type, IntPtr name,
        EnumLanguages callback, IntPtr param);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr BeginUpdateResourceW(string path, bool deleteExisting);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern bool UpdateResourceW(IntPtr update, IntPtr type, IntPtr name,
        ushort language, byte[] data, uint bytes);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool EndUpdateResourceW(IntPtr update, bool discard);

    private static void Win32(string operation)
    {
        throw new InvalidOperationException(operation + " failed: " + Marshal.GetLastWin32Error());
    }

    private static byte[] EnglishGroup(IntPtr library)
    {
        IntPtr resource = FindResourceExW(library, new IntPtr(14), new IntPtr(1), English);
        if (resource == IntPtr.Zero) Win32("FindResourceExW");
        IntPtr loaded = LoadResource(library, resource);
        if (loaded == IntPtr.Zero) Win32("LoadResource");
        IntPtr address = LockResource(loaded);
        if (address == IntPtr.Zero) Win32("LockResource");
        uint size = SizeofResource(library, resource);
        byte[] data = new byte[size];
        Marshal.Copy(address, data, 0, data.Length);
        return data;
    }

    public static void AddFrenchGroup(string path)
    {
        IntPtr library = LoadLibraryExW(path, IntPtr.Zero, DataFile);
        if (library == IntPtr.Zero) Win32("LoadLibraryExW");
        byte[] group;
        try { group = EnglishGroup(library); }
        finally { FreeLibrary(library); }

        IntPtr update = BeginUpdateResourceW(path, false);
        if (update == IntPtr.Zero) Win32("BeginUpdateResourceW");
        bool complete = false;
        try
        {
            if (!UpdateResourceW(update, new IntPtr(14), new IntPtr(1), French, group, (uint)group.Length))
                Win32("UpdateResourceW");
            complete = true;
        }
        finally
        {
            if (!EndUpdateResourceW(update, !complete) && complete) Win32("EndUpdateResourceW");
        }
    }

    public static ushort[] Languages(string path)
    {
        IntPtr library = LoadLibraryExW(path, IntPtr.Zero, DataFile);
        if (library == IntPtr.Zero) Win32("LoadLibraryExW");
        try
        {
            List<ushort> languages = new List<ushort>();
            if (!EnumResourceLanguagesW(library, new IntPtr(14), new IntPtr(1),
                    (module, type, name, language, param) =>
                    {
                        languages.Add(language);
                        return true;
                    }, IntPtr.Zero))
                Win32("EnumResourceLanguagesW");
            languages.Sort();
            return languages.ToArray();
        }
        finally
        {
            FreeLibrary(library);
        }
    }
}
'@
}

if (-not (Test-Path -LiteralPath $Executable -PathType Leaf)) {
    throw "Missing test executable: $Executable"
}
if (-not (Test-Path -LiteralPath $Artwork -PathType Leaf)) {
    throw "Missing test artwork: $Artwork"
}

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$directory = Join-Path $PSScriptRoot "..\..\..\cache\perf-test\icon-language-test-$stamp"
New-Item -ItemType Directory -Path $directory -Force | Out-Null
$copy = Join-Path $directory 'GTA6.exe'
Copy-Item -LiteralPath $Executable -Destination $copy -Force

$first = Set-ExecutableIcon -ExecutablePath $copy -ImagePath $Artwork
if (@($first.sizes).Count -ne 7) { throw 'The first icon did not contain seven sizes.' }
[Gta6IconLanguageProbe]::AddFrenchGroup($copy)
$before = @([Gta6IconLanguageProbe]::Languages($copy) | ForEach-Object { [int]$_ })
if (($before -join ',') -ne '1033,1036') {
    throw "The stale-language fixture was not installed: $($before -join ',')"
}

$second = Set-ExecutableIcon -ExecutablePath $copy -ImagePath $Artwork
$after = @([Gta6IconLanguageProbe]::Languages($copy) | ForEach-Object { [int]$_ })
if (($after -join ',') -ne '1033') {
    throw "A stale icon language survived: $($after -join ',')"
}
if ($second.iconSha256 -ne $first.iconSha256) {
    throw 'Removing the stale language changed the delivered English icon.'
}

[pscustomobject]@{
    executable = $copy
    languagesBefore = $before
    languagesAfter = $after
    sizes = @($second.sizes)
    iconSha256 = $second.iconSha256
    verified = $true
} | ConvertTo-Json -Depth 4
