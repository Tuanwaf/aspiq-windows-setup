# Turns Windows' "Automatically hide the taskbar" on or off at once, for the welcome guide: the frame takes the
# taskbar's place, so a taskbar always shown covers the bottom edge and the launcher's corner. Prints whether it hides
# itself afterwards, as JSON; without -AutoHide it only prints that.
param([ValidateSet('on', 'off', '')][string]$AutoHide = '')
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class AppBar {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int left, top, right, bottom; }
    [StructLayout(LayoutKind.Sequential)]
    public struct APPBARDATA { public int cbSize; public IntPtr hWnd; public uint message; public uint edge; public RECT rc; public IntPtr lParam; }
    [DllImport("shell32.dll")]
    public static extern UIntPtr SHAppBarMessage(uint msg, ref APPBARDATA data);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string className, string name);

    // ABM_SETSTATE with ABS_AUTOHIDE (1) or ABS_ALWAYSONTOP (2)
    public static void Set(bool autoHide) {
        var data = new APPBARDATA();
        data.cbSize = Marshal.SizeOf(data);
        data.hWnd = FindWindow("Shell_TrayWnd", null);
        data.lParam = (IntPtr)(autoHide ? 1 : 2);
        SHAppBarMessage(10, ref data);
    }

    // ABM_GETSTATE, live; the registry only catches up later
    public static bool Get() {
        var data = new APPBARDATA();
        data.cbSize = Marshal.SizeOf(data);
        return ((uint)SHAppBarMessage(4, ref data) & 1) != 0;
    }
}
"@
if ($AutoHide) { [AppBar]::Set($AutoHide -eq 'on') }
[AppBar]::Get() | ConvertTo-Json
