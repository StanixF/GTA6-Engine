# Builds a multi-resolution Windows icon from the source artwork and replaces
# the first icon group of an executable. The package hashes the result only
# after this step, so the published manifest always covers the delivered icon.
param()

$ErrorActionPreference = 'Stop'

if (-not ('Gta6ExecutableIcon' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;

public static class Gta6ExecutableIcon
{
    private const ushort IconResource = 3;
    private const ushort IconGroupResource = 14;
    private const uint DataFile = 0x2;
    private const ushort English = 1033;

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr BeginUpdateResourceW(string path, bool deleteExisting);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool UpdateResourceW(IntPtr update, IntPtr type, IntPtr name, ushort language, byte[] data, uint bytes);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool EndUpdateResourceW(IntPtr update, bool discard);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr LoadLibraryExW(string path, IntPtr file, uint flags);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern IntPtr FindResourceExW(IntPtr library, IntPtr type, IntPtr name, ushort language);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern IntPtr LoadResource(IntPtr library, IntPtr resource);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern IntPtr LockResource(IntPtr resource);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern uint SizeofResource(IntPtr library, IntPtr resource);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern bool FreeLibrary(IntPtr library);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern bool EnumResourceLanguagesW(IntPtr module, IntPtr type, IntPtr name,
        EnumLanguages callback, IntPtr param);

    private delegate bool EnumLanguages(IntPtr module, IntPtr type, IntPtr name,
        ushort language, IntPtr param);

    private static void Win32(string operation)
    {
        throw new Win32Exception(Marshal.GetLastWin32Error(), operation + " failed");
    }

    private static ushort Word(byte[] data, int at)
    {
        return BitConverter.ToUInt16(data, at);
    }

    private static uint Dword(byte[] data, int at)
    {
        return BitConverter.ToUInt32(data, at);
    }

    private static void PutWord(byte[] data, int at, ushort value)
    {
        byte[] word = BitConverter.GetBytes(value);
        Buffer.BlockCopy(word, 0, data, at, word.Length);
    }

    private static void PutDword(byte[] data, int at, uint value)
    {
        byte[] word = BitConverter.GetBytes(value);
        Buffer.BlockCopy(word, 0, data, at, word.Length);
    }

    public static void Apply(string executable, string iconFile)
    {
        byte[] icon = File.ReadAllBytes(iconFile);
        if (icon.Length < 6 || Word(icon, 0) != 0 || Word(icon, 2) != 1)
            throw new InvalidDataException("Not a Windows icon.");
        ushort count = Word(icon, 4);
        if (count == 0 || count > 256 || icon.Length < 6 + 16 * count)
            throw new InvalidDataException("Invalid icon directory.");

        // Resource-language enumeration needs a loaded module, not the update
        // handle returned by BeginUpdateResourceW. Collect old languages first,
        // then delete them through the update handle below.
        List<ushort> staleLanguages = new List<ushort>();
        IntPtr library = LoadLibraryExW(executable, IntPtr.Zero, DataFile);
        if (library == IntPtr.Zero) Win32("LoadLibraryExW");
        try
        {
            bool enumerated = EnumResourceLanguagesW(library,
                new IntPtr(IconGroupResource), new IntPtr(1),
                (module, type, name, language, param) =>
                {
                    if (language != English) staleLanguages.Add(language);
                    return true;
                }, IntPtr.Zero);
            if (!enumerated)
            {
                int error = Marshal.GetLastWin32Error();
                // A fresh executable may have no resource data/type/name
                // (1812-1814), or no matching language (1815). Those are valid
                // empty results; every other failure must stop the build instead
                // of leaving stale groups behind.
                if (error < 1812 || error > 1815)
                    throw new Win32Exception(error, "EnumResourceLanguagesW failed");
            }
        }
        finally
        {
            if (!FreeLibrary(library)) Win32("FreeLibrary");
        }

        IntPtr update = BeginUpdateResourceW(executable, false);
        if (update == IntPtr.Zero) Win32("BeginUpdateResourceW");
        bool complete = false;
        try
        {
            byte[] group = new byte[6 + 14 * count];
            PutWord(group, 0, 0);
            PutWord(group, 2, 1);
            PutWord(group, 4, count);
            for (ushort i = 0; i < count; i++)
            {
                int entry = 6 + 16 * i;
                int groupEntry = 6 + 14 * i;
                uint offset = Dword(icon, entry + 12);
                uint bytes = Dword(icon, entry + 8);
                if (bytes == 0 || offset > icon.Length || bytes > icon.Length - offset)
                    throw new InvalidDataException("An icon image lies outside the file.");
                byte[] image = new byte[bytes];
                Buffer.BlockCopy(icon, (int)offset, image, 0, (int)bytes);

                Buffer.BlockCopy(icon, entry, group, groupEntry, 8);
                PutDword(group, groupEntry + 8, bytes);
                PutWord(group, groupEntry + 12, (ushort)(i + 1));
                if (!UpdateResourceW(update, new IntPtr(IconResource), new IntPtr(i + 1),
                        English, image, bytes))
                    Win32("UpdateResourceW (icon image)");
            }
            // A previous build may carry group 1 in another UI language. Remove
            // those groups so the shell cannot select stale icon ids; the new
            // images and group below are deliberately English-only.
            foreach (ushort language in staleLanguages)
            {
                if (!UpdateResourceW(update, new IntPtr(IconGroupResource), new IntPtr(1),
                        language, null, 0))
                    Win32("UpdateResourceW (remove old icon group)");
            }
            if (!UpdateResourceW(update, new IntPtr(IconGroupResource), new IntPtr(1),
                    English, group, (uint)group.Length))
                Win32("UpdateResourceW (icon group)");
            complete = true;
        }
        finally
        {
            if (!EndUpdateResourceW(update, !complete) && complete)
                Win32("EndUpdateResourceW");
        }
    }

    private static byte[] Resource(IntPtr library, ushort type, ushort id)
    {
        IntPtr found = FindResourceExW(library, new IntPtr(type), new IntPtr(id), English);
        if (found == IntPtr.Zero) Win32("FindResourceW");
        IntPtr loaded = LoadResource(library, found);
        if (loaded == IntPtr.Zero) Win32("LoadResource");
        IntPtr address = LockResource(loaded);
        if (address == IntPtr.Zero) Win32("LockResource");
        uint size = SizeofResource(library, found);
        byte[] data = new byte[size];
        Marshal.Copy(address, data, 0, data.Length);
        return data;
    }

    /// Reconstructs icon group 1 exactly as an .ico file for hashing.
    public static byte[] Read(string executable)
    {
        IntPtr library = LoadLibraryExW(executable, IntPtr.Zero, DataFile);
        if (library == IntPtr.Zero) Win32("LoadLibraryExW");
        try
        {
            byte[] group = Resource(library, IconGroupResource, 1);
            if (group.Length < 6 || Word(group, 2) != 1)
                throw new InvalidDataException("Invalid executable icon group.");
            ushort count = Word(group, 4);
            if (count == 0 || count > 256 || group.Length < 6 + 14 * count)
                throw new InvalidDataException("Invalid executable icon directory.");
            using (MemoryStream stream = new MemoryStream())
            using (BinaryWriter writer = new BinaryWriter(stream))
            {
                writer.Write((ushort)0);
                writer.Write((ushort)1);
                writer.Write(count);
                uint offset = (uint)(6 + 16 * count);
                for (ushort i = 0; i < count; i++)
                {
                    int entry = 6 + 14 * i;
                    byte[] image = Resource(library, IconResource, Word(group, entry + 12));
                    byte[] directory = new byte[16];
                    Buffer.BlockCopy(group, entry, directory, 0, 12);
                    PutDword(directory, 8, (uint)image.Length);
                    PutDword(directory, 12, offset);
                    writer.Write(directory);
                    offset += (uint)image.Length;
                }
                for (ushort i = 0; i < count; i++)
                {
                    int entry = 6 + 14 * i;
                    writer.Write(Resource(library, IconResource, Word(group, entry + 12)));
                }
                writer.Flush();
                return stream.ToArray();
            }
        }
        finally
        {
            FreeLibrary(library);
        }
    }
}
'@
}

function New-IconFile {
    param([Parameter(Mandatory = $true)][string]$ImagePath)

    if (-not (Test-Path -LiteralPath $ImagePath -PathType Leaf)) {
        throw "Missing icon artwork: $ImagePath"
    }
    Add-Type -AssemblyName System.Drawing
    $sizes = @(16, 24, 32, 48, 64, 128, 256)
    $source = [System.Drawing.Image]::FromFile($ImagePath)
    try {
        $side = [Math]::Min($source.Width, $source.Height)
        $left = [int](($source.Width - $side) / 2)
        $top = [int](($source.Height - $side) / 2)
        $crop = [System.Drawing.Rectangle]::new($left, $top, $side, $side)
        $images = [System.Collections.Generic.List[byte[]]]::new()
        foreach ($size in $sizes) {
            $bitmap = [System.Drawing.Bitmap]::new($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
            try {
                $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
                try {
                    $graphics.Clear([System.Drawing.Color]::Transparent)
                    $graphics.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
                    $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                    $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
                    $graphics.DrawImage($source, [System.Drawing.Rectangle]::new(0, 0, $size, $size), $crop, [System.Drawing.GraphicsUnit]::Pixel)
                } finally {
                    $graphics.Dispose()
                }
                $png = [System.IO.MemoryStream]::new()
                try {
                    $bitmap.Save($png, [System.Drawing.Imaging.ImageFormat]::Png)
                    $images.Add($png.ToArray())
                } finally {
                    $png.Dispose()
                }
            } finally {
                $bitmap.Dispose()
            }
        }

        $stream = [System.IO.MemoryStream]::new()
        $writer = [System.IO.BinaryWriter]::new($stream)
        try {
            $writer.Write([uint16]0)
            $writer.Write([uint16]1)
            $writer.Write([uint16]$sizes.Count)
            $offset = [uint32](6 + 16 * $sizes.Count)
            for ($i = 0; $i -lt $sizes.Count; $i++) {
                $size = $sizes[$i]
                $image = $images[$i]
                $writer.Write([byte]$(if ($size -eq 256) { 0 } else { $size }))
                $writer.Write([byte]$(if ($size -eq 256) { 0 } else { $size }))
                $writer.Write([byte]0)
                $writer.Write([byte]0)
                $writer.Write([uint16]1)
                $writer.Write([uint16]32)
                $writer.Write([uint32]$image.Length)
                $writer.Write([uint32]$offset)
                $offset += [uint32]$image.Length
            }
            foreach ($image in $images) { $writer.Write($image) }
            $writer.Flush()
            $temporary = [System.IO.Path]::GetTempFileName()
            try {
                [System.IO.File]::WriteAllBytes($temporary, $stream.ToArray())
                return $temporary
            } catch {
                Remove-Item -LiteralPath $temporary -Force -ErrorAction SilentlyContinue
                throw
            }
        } finally {
            $writer.Dispose()
            $stream.Dispose()
        }
    } finally {
        $source.Dispose()
    }
}

function Set-ExecutableIcon {
    param(
        [Parameter(Mandatory = $true)][string]$ExecutablePath,
        [Parameter(Mandatory = $true)][string]$ImagePath
    )
    $temporary = $null
    try {
        $temporary = New-IconFile -ImagePath $ImagePath
        [Gta6ExecutableIcon]::Apply($ExecutablePath, $temporary)
        $record = Get-ExecutableIconRecord -ExecutablePath $ExecutablePath
        $record | Add-Member -NotePropertyName sourceSha256 -NotePropertyValue (Get-FileHash -LiteralPath $ImagePath -Algorithm SHA256).Hash.ToLowerInvariant()
        return $record
    } finally {
        if ($null -ne $temporary) { Remove-Item -LiteralPath $temporary -Force -ErrorAction SilentlyContinue }
    }
}

function Get-ExecutableIconRecord {
    param([Parameter(Mandatory = $true)][string]$ExecutablePath)
    $bytes = [Gta6ExecutableIcon]::Read($ExecutablePath)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $hash = ([System.BitConverter]::ToString($sha.ComputeHash($bytes))).Replace('-', '').ToLowerInvariant()
    } finally {
        $sha.Dispose()
    }
    $count = [System.BitConverter]::ToUInt16($bytes, 4)
    $sizes = @()
    for ($i = 0; $i -lt $count; $i++) {
        $entry = 6 + 16 * $i
        $width = [int]$bytes[$entry]
        $height = [int]$bytes[$entry + 1]
        $sizes += $(if ($width -eq 0) { 256 } else { $width })
    }
    [pscustomobject]@{
        schemaVersion = 1
        entries = [int]$count
        sizes = $sizes
        iconSha256 = $hash
    }
}
