# Prints Windows' wallpaper, then again each time it changes, for FrameWallpaperSync. It waits on Windows' notice that
# HKCU\Control Panel\Desktop changed, so it uses no CPU between changes, and runs for as long as YASB does.
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class RegWatch {
    [DllImport("advapi32.dll")]
    public static extern int RegNotifyChangeKeyValue(IntPtr key, bool subtree, uint filter, IntPtr ev, bool async);
}
"@
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Control Panel\Desktop')
$last = $null
while ($true) {
    $now = [string]$key.GetValue('WallPaper')
    if ($now -ne $last) {
        $last = $now
        [Console]::Out.WriteLine($now)
        [Console]::Out.Flush()
    }
    # 4: a value was set. Blocks until then
    if ([RegWatch]::RegNotifyChangeKeyValue($key.Handle.DangerousGetHandle(), $false, 4, [IntPtr]::Zero, $false) -ne 0) {
        Start-Sleep -Seconds 5
    }
}
