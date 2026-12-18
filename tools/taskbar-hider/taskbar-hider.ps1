# Keeps the Windows taskbar hidden for the yasbelestia frame, and makes a lone press of the Windows key open the
# theme's launcher (Alt+Space) instead of the Start menu. Windows-key shortcuts (Win+E, Win+R, Win+Shift+S, Win+L...)
# still work, and Ctrl+Esc still opens the normal Start menu.
#
# Runs at login from HKCU\...\Run ("TaskbarHider"). Usage:
#   taskbar-hider.ps1            run (one copy at a time)
#   taskbar-hider.ps1 -Restore   stop it and show the taskbar again
#
# The keyboard hook only looks at whether a key is the Windows key and whether another key was pressed while it was
# held. Nothing is logged or saved.
param([switch]$Restore)

Add-Type -ReferencedAssemblies System.Windows.Forms @"
using System;
using System.Runtime.InteropServices;
using System.Windows.Forms;

public static class TaskbarHider {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string cls, string name);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string name);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr SetWindowsHookEx(int id, HookProc proc, IntPtr mod, uint thread);
    [DllImport("user32.dll")] static extern IntPtr CallNextHookEx(IntPtr hook, int code, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern bool UnhookWindowsHookEx(IntPtr hook);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr GetModuleHandle(string name);
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);

    delegate IntPtr HookProc(int code, IntPtr w, IntPtr l);

    [StructLayout(LayoutKind.Sequential)]
    struct KBDLLHOOKSTRUCT { public uint vk, scan, flags, time; public IntPtr extra; }

    const int SW_HIDE = 0, SW_SHOW = 5;
    const int WH_KEYBOARD_LL = 13, WM_KEYDOWN = 0x100, WM_KEYUP = 0x101, WM_SYSKEYDOWN = 0x104, WM_SYSKEYUP = 0x105;
    const uint LLKHF_INJECTED = 0x10, KEYEVENTF_KEYUP = 0x2;
    const byte VK_LWIN = 0x5B, VK_RWIN = 0x5C, VK_MENU = 0x12, VK_SPACE = 0x20, VK_MASK = 0xE8; // 0xE8: unassigned

    static HookProc proc = Hook;   // kept in a field so the GC doesn't collect it
    static IntPtr hook;
    static bool winDown, winUsed;

    static void ForEachTaskbar(Action<IntPtr> act) {
        IntPtr main = FindWindow("Shell_TrayWnd", null);
        if (main != IntPtr.Zero) act(main);
        IntPtr other = IntPtr.Zero;
        while ((other = FindWindowEx(IntPtr.Zero, other, "Shell_SecondaryTrayWnd", null)) != IntPtr.Zero) act(other);
    }

    public static void HideTaskbars() { ForEachTaskbar(h => { if (IsWindowVisible(h)) ShowWindow(h, SW_HIDE); }); }
    public static void ShowTaskbars() { ForEachTaskbar(h => ShowWindow(h, SW_SHOW)); }

    static IntPtr Hook(int code, IntPtr w, IntPtr l) {
        if (code >= 0) {
            var k = (KBDLLHOOKSTRUCT)Marshal.PtrToStructure(l, typeof(KBDLLHOOKSTRUCT));
            if ((k.flags & LLKHF_INJECTED) == 0) {
                int msg = w.ToInt32();
                bool down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN, up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
                bool isWin = k.vk == VK_LWIN || k.vk == VK_RWIN;
                if (isWin && down && !winDown) { winDown = true; winUsed = false; }
                else if (!isWin && down && winDown) winUsed = true;   // a Win+key shortcut: leave it to Windows
                else if (isWin && up && winDown) {
                    winDown = false;
                    if (!winUsed) {
                        // A lone Win press: a masking key stops Windows opening Start when Win is released, then the
                        // launcher's Alt+Space is sent once the Win release has gone through.
                        keybd_event(VK_MASK, 0, 0, UIntPtr.Zero);
                        keybd_event(VK_MASK, 0, KEYEVENTF_KEYUP, UIntPtr.Zero);
                        var t = new Timer { Interval = 30 };
                        t.Tick += (s, e) => {
                            t.Stop(); t.Dispose();
                            keybd_event(VK_MENU, 0, 0, UIntPtr.Zero);
                            keybd_event(VK_SPACE, 0, 0, UIntPtr.Zero);
                            keybd_event(VK_SPACE, 0, KEYEVENTF_KEYUP, UIntPtr.Zero);
                            keybd_event(VK_MENU, 0, KEYEVENTF_KEYUP, UIntPtr.Zero);
                        };
                        t.Start();
                    }
                }
            }
        }
        return CallNextHookEx(hook, code, w, l);
    }

    public static void Run() {
        hook = SetWindowsHookEx(WH_KEYBOARD_LL, proc, GetModuleHandle(null), 0);
        // Windows shows the taskbar again now and then (Explorer restarts, Start, fullscreen changes): hide it again
        var keep = new Timer { Interval = 400 };
        keep.Tick += (s, e) => HideTaskbars();
        keep.Start();
        HideTaskbars();
        Application.ApplicationExit += (s, e) => { UnhookWindowsHookEx(hook); ShowTaskbars(); };
        Application.Run();
    }
}
"@

$self = $PID
$others = Get-CimInstance Win32_Process -Filter "Name = 'powershell.exe'" |
    Where-Object { $_.ProcessId -ne $self -and $_.CommandLine -match 'taskbar-hider\.ps1' -and $_.CommandLine -notmatch '-Restore' }

if ($Restore) {
    $others | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    [TaskbarHider]::ShowTaskbars()
    return
}
if ($others) { return }   # already running

try { [TaskbarHider]::Run() } finally { [TaskbarHider]::ShowTaskbars() }
