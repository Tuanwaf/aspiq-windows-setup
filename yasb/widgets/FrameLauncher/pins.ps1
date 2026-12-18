# The apps pinned to the taskbar, in their order there, with an icon for each: Windows' own, 64 px with its
# transparency, made once from the app's Start menu shortcut, its program or, for a packaged app, its Apps folder
# entry, and kept in %LOCALAPPDATA%\YASB\data\launcher-icons. YASB's icon URLs only serve icons its own services have
# made, so the launcher can't use them for these. Writes JSON: [{ "id", "name", "shortcut", "aumid", "exe", "icon" }],
# icon a file path, "" when Windows has none.
$ErrorActionPreference = "SilentlyContinue"
[Console]::OutputEncoding = [Text.Encoding]::UTF8

$pins = Get-Content -Raw -Encoding UTF8 "$env:LOCALAPPDATA\YASB\services\taskbar\pins.json" | ConvertFrom-Json
if (-not $pins) { "[]"; exit }
$order = @($pins.pinned_order) + @($pins.pinned_apps.PSObject.Properties.Name | Where-Object { $_ -notin $pins.pinned_order })
$cache = "$env:LOCALAPPDATA\YASB\data\launcher-icons"
New-Item -ItemType Directory -Force $cache | Out-Null

$apps = foreach ($id in $order) {
    $pin = $pins.pinned_apps.$id
    if (-not $pin) { continue }
    $aumid = if ($id -like "aumid:*") { $id.Substring(6) } else { "" }
    $exe = if ($id -like "path:*") { $id.Substring(5) } else { "" }
    $shortcut = [string]$pin.shortcut_path
    $source = if ($shortcut -and (Test-Path $shortcut)) { $shortcut } elseif ($exe) { $exe } else { "shell:AppsFolder\$aumid" }
    # Named after where it comes from, so a change of shortcut makes a new one
    $hash = [BitConverter]::ToString([Security.Cryptography.SHA1]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($source))).Replace("-", "").Substring(0, 16)
    [pscustomobject]@{
        id = $id
        name = if ($pin.title) { [string]$pin.title } elseif ($exe) { [IO.Path]::GetFileNameWithoutExtension($exe) } else { $aumid }
        shortcut = $shortcut
        aumid = $aumid
        exe = $exe
        source = $source
        icon = Join-Path $cache "$hash.png"
    }
}

$missing = @($apps | Where-Object { -not (Test-Path $_.icon) })
if ($missing.Count -gt 0) {
    Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class ShellIcon {
    [ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellItemImageFactory { [PreserveSig] int GetImage(SIZE size, int flags, out IntPtr bitmap); }
    [StructLayout(LayoutKind.Sequential)] struct SIZE { public int cx, cy; public SIZE(int x, int y) { cx = x; cy = y; } }
    [StructLayout(LayoutKind.Sequential)] struct BITMAP { public int type, width, height, widthBytes; public ushort planes, bitsPixel; public IntPtr bits; }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
    static extern void SHCreateItemFromParsingName(string path, IntPtr bindContext, [MarshalAs(UnmanagedType.LPStruct)] Guid riid, out IShellItemImageFactory factory);
    [DllImport("gdi32.dll")] static extern int GetObject(IntPtr handle, int size, out BITMAP bitmap);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr handle);

    // SIIGBF_ICONONLY: the icon, never a thumbnail of the file
    public static bool Save(string source, string file, int size) {
        IShellItemImageFactory factory;
        SHCreateItemFromParsingName(source, IntPtr.Zero, typeof(IShellItemImageFactory).GUID, out factory);
        IntPtr handle;
        if (factory.GetImage(new SIZE(size, size), 0x4, out handle) != 0) return false;
        try {
            BITMAP info;
            GetObject(handle, Marshal.SizeOf(typeof(BITMAP)), out info);
            if (info.bits == IntPtr.Zero || info.bitsPixel != 32) return false;
            using (var dib = new Bitmap(info.width, info.height, info.widthBytes, PixelFormat.Format32bppPArgb, info.bits))
            using (var copy = new Bitmap(dib)) {
                // A bottom-up DIB, as Windows gives it
                copy.RotateFlip(RotateFlipType.RotateNoneFlipY);
                copy.Save(file, ImageFormat.Png);
            }
            return true;
        } finally { DeleteObject(handle); }
    }
}
"@
    foreach ($app in $missing) {
        try { [void][ShellIcon]::Save($app.source, $app.icon, 64) } catch {}
    }
}

ConvertTo-Json -Compress -InputObject @($apps | ForEach-Object {
    [ordered]@{
        id = $_.id; name = $_.name; shortcut = $_.shortcut; aumid = $_.aumid; exe = $_.exe
        icon = if (Test-Path $_.icon) { $_.icon.Replace("\", "/") } else { "" }
    }
})
