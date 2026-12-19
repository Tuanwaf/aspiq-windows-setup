using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Drawing;
using System.Windows.Forms;

// Runs unelevated at logon (HKCU Run key, started by Explorer). At logon it starts komorebi, whkd and YASB itself:
// komorebi exits with "failed call to AllowSetForegroundWindow" when it may not take focus, and Task Scheduler
// processes never may (MSI Center's PowerModeWatcher holds the foreground at logon). Explorer-started apps can.
// Then it runs unelevated. Every few seconds it asks komorebi for its state; if komorebi is running
// but stops answering several times in a row, it runs the admin task \Komorebi\Restart (no UAC).
// If komorebi and whkd are both stopped it does nothing, so Stop still works; whkd alone means komorebi died.
// Log: watchdog.log next to the exe.
static class Watchdog
{
    const string Komorebic = @"C:\Program Files\komorebi\bin\komorebic.exe"; // not komorebic-no-console.exe: that wrapper always exits 0, hiding failures
    const int IntervalMs = 10000;      // between checks
    const int AnswerTimeoutMs = 5000;  // komorebi must answer "state" within this
    const int FailuresToRestart = 3;   // consecutive missed answers before restarting
    const int StartupGraceMs = 15000;  // after its own logon start, before the first check
    const string Komorebi = @"C:\Program Files\komorebi\bin\komorebi.exe";
    const string Whkd = @"C:\Program Files\whkd\bin\whkd.exe";
    static readonly string LocalAppData = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
    static readonly string KomorebiLog = Path.Combine(LocalAppData, @"KomorebiControl\komorebi.log");
    const int RestartGraceMs = 60000;  // after a restart, before checking again
    const int YasbLogonDelayMs = 5000;      // at logon, between komorebi answering and starting YASB
    const int YasbFailuresToRestart = 2;    // consecutive checks with a hung YASB window before restarting YASB
    const int YasbRestartGraceMs = 20000;   // after restarting YASB, before checking again

    static readonly string LogPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "watchdog.log");

    static int Main()
    {
        bool created;
        using (Mutex single = new Mutex(true, @"Local\KomorebiWatchdog", out created))
        {
            if (!created) return 0; // already running
            TrimLog();
            Log("watchdog started");
            try { StartAll(); } catch (Exception e) { Log("logon start failed: " + e.Message); }
            Thread.Sleep(StartupGraceMs);

            int failures = 0, yasbHung = 0;
            while (true)
            {
                // a hung YASB first: it is what froze komorebi at the 13:59 logon, and restarting only YASB is quicker
                if (YasbHung())
                {
                    yasbHung++;
                    Log("yasb not responding (" + yasbHung + "/" + YasbFailuresToRestart + ")");
                    if (yasbHung >= YasbFailuresToRestart)
                    {
                        Log("yasb hung: restarting only yasb");
                        RestartYasb();
                        yasbHung = 0;
                        failures = 0;
                        Thread.Sleep(YasbRestartGraceMs);
                        continue;
                    }
                }
                else if (yasbHung > 0) { Log("yasb responding again"); yasbHung = 0; }

                bool komorebiUp = IsRunning("komorebi");
                if (!komorebiUp && !IsRunning("whkd"))
                {
                    failures = 0; // both stopped on purpose (Stop ends both), or not started yet: leave it alone
                }
                else if (!komorebiUp)
                {
                    // whkd without komorebi: komorebi died (seen at logon on 2026-12-19 13:10), not a deliberate stop
                    failures++;
                    Log("komorebi is not running but whkd is (" + failures + "/" + FailuresToRestart + ")");
                    if (failures >= FailuresToRestart)
                    {
                        Log("komorebi gone: running \\Komorebi\\Restart");
                        Log("restart task exit code " + Run("schtasks.exe", "/run /tn \"\\Komorebi\\Restart\"", 15000));
                        failures = 0;
                        Thread.Sleep(RestartGraceMs);
                        Log("komorebi " + (IsRunning("komorebi") && Answers() ? "answers after restart" : "still not answering after restart"));
                        continue;
                    }
                }
                else if (Answers())
                {
                    if (failures > 0) Log("komorebi answered again after " + failures + " missed check(s)");
                    failures = 0;
                }
                else
                {
                    failures++;
                    Log("komorebi did not answer (" + failures + "/" + FailuresToRestart + ")" + HungWindows());
                    if (failures >= FailuresToRestart)
                    {
                        Log("komorebi frozen: running \\Komorebi\\Restart");
                        Log("restart task exit code " + Run("schtasks.exe", "/run /tn \"\\Komorebi\\Restart\"", 15000));
                        failures = 0;
                        Thread.Sleep(RestartGraceMs);
                        Log("komorebi " + (IsRunning("komorebi") && Answers() ? "answers after restart" : "still not answering after restart"));
                        continue;
                    }
                }
                Thread.Sleep(failures > 0 || yasbHung > 0 ? 3000 : IntervalMs); // recheck quickly once something looks wrong
            }
        }
    }

    // Logon start of komorebi, whkd and YASB (same steps as KomorebiControl /start, but unelevated and from here)
    static void StartAll()
    {
        if (!IsRunning("komorebi"))
        {
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(KomorebiLog));
                if (File.Exists(KomorebiLog)) File.Copy(KomorebiLog, KomorebiLog + ".old", true);
                File.Delete(KomorebiLog);
            }
            catch (Exception) { }
            for (int attempt = 1; attempt <= 6 && !IsRunning("komorebi"); attempt++)
            {
                Fg.SetLockTimeout(0);
                Fg.Holder holder = Fg.TakeForeground(); // focus + AllowSetForegroundWindow(ASFW_ANY)
                Log("logon start attempt " + attempt + ": " + Fg.Describe() + ", took focus " + holder.Got);
                try { File.AppendAllText(KomorebiLog, "==== " + DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss") + " watchdog start, attempt " + attempt + Environment.NewLine); } catch (Exception) { }
                // through a hidden cmd so its output lands in komorebi.log
                Launch(Path.Combine(Environment.SystemDirectory, "cmd.exe"), "/c \"\"" + Komorebi + "\" >> \"" + KomorebiLog + "\" 2>&1\"");
                WaitFor(delegate { return IsRunning("komorebi"); }, 3000);
                Thread.Sleep(3000); // it gives up on AllowSetForegroundWindow within this time
                holder.Dispose();
                if (!IsRunning("komorebi")) { Log("komorebi exited right after starting"); Thread.Sleep(2000); }
            }
        }
        else Log("komorebi already running at logon");
        if (!IsRunning("komorebi")) { Log("logon start gave up; the checks below will run \\Komorebi\\Restart"); return; }
        if (!IsRunning("whkd")) Launch(Whkd, "");
        if (!WaitFor(delegate { return Answers(); }, 20000)) { Log("komorebi did not answer within 20 s"); return; }
        Log("komorebi answers, whkd " + IsRunning("whkd") + "; starting yasb in " + YasbLogonDelayMs / 1000 + " s");
        // YASB only well after komorebi answers: started 1 s after (13:59 logon) it hung after "Virtual desktop COM ready",
        // and komorebi then blocked writing to its subscriber pipe and froze too
        Thread.Sleep(YasbLogonDelayMs);
        if (!IsRunning("yasb")) StartYasb();
        Log("logon start done: komorebi " + IsRunning("komorebi") + ", whkd " + IsRunning("whkd") + ", yasb " + IsRunning("yasb"));
    }

    static readonly string YasbLog = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), @".config\yasb\yasb.log");
    const int YasbBarsWithinMs = 8000;  // a good YASB logs "Created on Screen" ~1 s after launch
    const int YasbLaunchTries = 4;

    // The first YASB after every login today (13:59, 14:06, 14:16, 14:28) hung after "Virtual desktop COM ready"
    // and never created its bars; a relaunch right after always worked. The taskbar was answering (14:28 login), so
    // that was not it. Cause unknown, so: launch, check yasb.log for its bars within a few seconds, else kill and relaunch.
    static void StartYasb()
    {
        // Through Explorer, like the Restart task: a YASB started by the watchdog itself (even shell-executed)
        // hangs after "Virtual desktop COM ready" and never creates its bars (2026-12-19 14:06 login).
        string yasb = Path.Combine(LocalAppData, @"Programs\YASB\yasb.exe");
        for (int attempt = 1; attempt <= YasbLaunchTries; attempt++)
        {
            long logStart = LogLength(YasbLog);
            Stopwatch sw = Stopwatch.StartNew();
            Launch(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "explorer.exe"), "\"" + yasb + "\"");
            bool bars = WaitFor(delegate { return LogSince(YasbLog, logStart).Contains("Created on Screen"); }, YasbBarsWithinMs);
            if (bars) { Log("yasb attempt " + attempt + ": bars created after " + sw.ElapsedMilliseconds + " ms"); return; }
            Log("yasb attempt " + attempt + ": no bars after " + YasbBarsWithinMs / 1000 + " s, running " + IsRunning("yasb") + "; killing it");
            KillYasb();
            if (!WaitFor(delegate { return Answers(); }, 20000)) { Log("komorebi not answering after killing yasb; leaving it to the komorebi checks"); return; }
            Thread.Sleep(1000);
        }
        Log("yasb: gave up after " + YasbLaunchTries + " tries");
    }

    static void KillYasb()
    {
        foreach (Process p in Process.GetProcessesByName("yasb"))
        {
            try { p.Kill(); p.WaitForExit(5000); } catch (Exception e) { Log("could not end yasb " + p.Id + ": " + e.Message); }
            p.Dispose();
        }
    }

    static long LogLength(string path)
    {
        try { return new FileInfo(path).Length; } catch (Exception) { return 0; }
    }

    // Text appended to a file after offset (YASB keeps its log open, so share read/write)
    static string LogSince(string path, long offset)
    {
        try
        {
            using (FileStream fs = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
            {
                if (fs.Length < offset) offset = 0; // rotated
                fs.Seek(offset, SeekOrigin.Begin);
                using (StreamReader r = new StreamReader(fs)) return r.ReadToEnd();
            }
        }
        catch (Exception) { return ""; }
    }

    const int TaskbarPingTimeoutMs = 2000;  // one WM_NULL to Shell_TrayWnd must come back within this
    const int TaskbarFastMs = 250;          // a reply faster than this counts as "answering promptly"
    const int TaskbarOkInARow = 5;          // prompt replies in a row (500 ms apart) before starting YASB
    const int TaskbarMaxWaitMs = 60000;     // start YASB anyway after this

    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string cls, string name);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr w, IntPtr l, uint flags, uint timeoutMs, out IntPtr result);
    const uint WM_NULL = 0, SMTO_ABORTIFHUNG = 0x2;

    // Waits until Explorer's taskbar window answers WM_NULL promptly TaskbarOkInARow times in a row; logs what it saw
    static void WaitForTaskbar()
    {
        Stopwatch total = Stopwatch.StartNew();
        int inARow = 0, pings = 0, slow = 0, timeouts = 0, missing = 0;
        long worst = 0;
        while (inARow < TaskbarOkInARow && total.ElapsedMilliseconds < TaskbarMaxWaitMs)
        {
            IntPtr tray = FindWindow("Shell_TrayWnd", null);
            if (tray == IntPtr.Zero) { missing++; inARow = 0; Thread.Sleep(500); continue; }
            pings++;
            Stopwatch one = Stopwatch.StartNew();
            IntPtr r;
            bool ok = SendMessageTimeout(tray, WM_NULL, IntPtr.Zero, IntPtr.Zero, SMTO_ABORTIFHUNG, TaskbarPingTimeoutMs, out r) != IntPtr.Zero;
            long ms = one.ElapsedMilliseconds;
            if (ms > worst) worst = ms;
            if (!ok) { timeouts++; inARow = 0; }
            else if (ms > TaskbarFastMs) { slow++; inARow = 0; }
            else inARow++;
            if (inARow < TaskbarOkInARow) Thread.Sleep(500);
        }
        Log("taskbar " + (inARow >= TaskbarOkInARow ? "answering" : "NOT answering promptly, starting yasb anyway") +
            " after " + total.ElapsedMilliseconds + " ms (pings " + pings + ", slow " + slow + ", timeouts " + timeouts +
            ", no window " + missing + ", worst " + worst + " ms)");
    }

    // A hung YASB freezes komorebi: komorebi holds its window manager lock while writing to YASB's
    // subscriber pipe, and only lets go once YASB is gone. Killing just YASB frees komorebi in seconds.
    static void RestartYasb()
    {
        KillYasb();
        bool answers = WaitFor(delegate { return Answers(); }, 20000);
        Log("yasb ended; komorebi " + (answers ? "answers" : "still not answering"));
        if (!answers) return; // leave it to the komorebi checks; Restart starts YASB again
        Thread.Sleep(3000);
        if (!IsRunning("yasb")) StartYasb();
        Log("yasb restarted: " + IsRunning("yasb"));
    }

    // True if any top-level window of a yasb process is not responding (IsHungAppWindow: no messages for 5 s)
    static bool YasbHung()
    {
        Process[] procs = Process.GetProcessesByName("yasb");
        System.Collections.Generic.HashSet<uint> pids = new System.Collections.Generic.HashSet<uint>();
        foreach (Process p in procs) { pids.Add((uint)p.Id); p.Dispose(); }
        if (pids.Count == 0) return false;
        bool hung = false;
        try
        {
            EnumWindows(delegate (IntPtr hwnd, IntPtr l)
            {
                uint pid; GetWindowThreadProcessId(hwnd, out pid);
                if (pids.Contains(pid) && IsHungAppWindow(hwnd)) { hung = true; return false; }
                return true;
            }, IntPtr.Zero);
        }
        catch (Exception) { }
        return hung;
    }

    static void Launch(string file, string arguments, bool shell = false)
    {
        ProcessStartInfo info = new ProcessStartInfo(file, arguments);
        info.UseShellExecute = shell;
        info.CreateNoWindow = !shell;
        info.WorkingDirectory = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        try { using (Process.Start(info)) { } }
        catch (Exception e) { Log("could not start " + file + ": " + e.Message); }
    }

    static bool WaitFor(Func<bool> condition, int timeoutMs)
    {
        Stopwatch timer = Stopwatch.StartNew();
        while (timer.ElapsedMilliseconds < timeoutMs)
        {
            if (condition()) return true;
            Thread.Sleep(300);
        }
        return condition();
    }

    // Diagnostic: top-level windows that are not responding. komorebi talks to every window at start,
    // so one hung window at logon could be what keeps it from answering.
    delegate bool EnumProc(IntPtr hwnd, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool IsHungAppWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder sb, int max);

    static string HungWindows()
    {
        StringBuilder found = new StringBuilder();
        try
        {
            EnumWindows(delegate (IntPtr hwnd, IntPtr l)
            {
                if (!IsHungAppWindow(hwnd)) return true;
                uint pid; GetWindowThreadProcessId(hwnd, out pid);
                StringBuilder cls = new StringBuilder(256); GetClassName(hwnd, cls, 256);
                string name = "?";
                try { using (Process p = Process.GetProcessById((int)pid)) name = p.ProcessName; } catch { }
                found.Append(" [" + name + " pid " + pid + " class " + cls + "]");
                return true;
            }, IntPtr.Zero);
        }
        catch (Exception e) { return "; hung check failed: " + e.Message; }
        return found.Length == 0 ? "; no hung windows" : "; hung windows:" + found;
    }

    static bool Answers()
    {
        return Run(Komorebic, "state", AnswerTimeoutMs) == 0;
    }

    static bool IsRunning(string name)
    {
        Process[] found = Process.GetProcessesByName(name);
        foreach (Process p in found) p.Dispose();
        return found.Length > 0;
    }

    // Exit code, or -1 if it timed out or couldn't start
    static int Run(string file, string arguments, int timeoutMs)
    {
        ProcessStartInfo info = new ProcessStartInfo(file, arguments);
        info.UseShellExecute = false;
        info.CreateNoWindow = true;
        info.RedirectStandardOutput = true;
        info.RedirectStandardError = true;
        try
        {
            using (Process p = Process.Start(info))
            {
                // drain output so a large state dump can't block the pipe
                p.OutputDataReceived += delegate { };
                p.ErrorDataReceived += delegate { };
                p.BeginOutputReadLine();
                p.BeginErrorReadLine();
                if (p.WaitForExit(timeoutMs)) { p.WaitForExit(); return p.ExitCode; }
                try { p.Kill(); } catch (Exception) { }
                return -1;
            }
        }
        catch (Exception) { return -1; }
    }

    static void Log(string message)
    {
        try { File.AppendAllText(LogPath, DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss") + "  " + message + Environment.NewLine); }
        catch (Exception) { }
    }

    static void TrimLog()
    {
        try
        {
            if (File.Exists(LogPath) && new FileInfo(LogPath).Length > 256 * 1024)
            {
                string[] lines = File.ReadAllLines(LogPath);
                string[] keep = new string[Math.Min(500, lines.Length)];
                Array.Copy(lines, lines.Length - keep.Length, keep, 0, keep.Length);
                File.WriteAllLines(LogPath, keep);
            }
        }
        catch (Exception) { }
    }
}

// Foreground (focus) permission helpers for launching komorebi; see Watchdog.StartAll
static class Fg
{
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint from, uint to, bool attach);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool BringWindowToTop(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool AllowSetForegroundWindow(uint pid);
    [DllImport("user32.dll")] static extern bool SystemParametersInfo(uint action, uint param, IntPtr pv, uint flags);
    [DllImport("user32.dll")] static extern bool SystemParametersInfo(uint action, uint param, ref uint pv, uint flags);
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LastInputInfo info);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [StructLayout(LayoutKind.Sequential)] struct LastInputInfo { public uint cbSize; public uint dwTime; }

    static bool lastSet;

    public static void SetLockTimeout(uint ms)
    {
        lastSet = SystemParametersInfo(0x2001 /* SPI_SETFOREGROUNDLOCKTIMEOUT */, 0, (IntPtr)ms, 2 /* SPIF_SENDCHANGE */);
    }

    // Foreground window, lock timeout and user idle time, for control.log
    public static string Describe()
    {
        uint timeout = 0;
        SystemParametersInfo(0x2000 /* SPI_GETFOREGROUNDLOCKTIMEOUT */, 0, ref timeout, 0);
        LastInputInfo li = new LastInputInfo();
        li.cbSize = (uint)Marshal.SizeOf(li);
        GetLastInputInfo(ref li);
        uint idle = unchecked((uint)Environment.TickCount - li.dwTime);
        IntPtr fg = GetForegroundWindow();
        string owner = "none";
        if (fg != IntPtr.Zero)
        {
            uint pid;
            GetWindowThreadProcessId(fg, out pid);
            try { using (Process p = Process.GetProcessById((int)pid)) owner = p.ProcessName + " " + pid; }
            catch (Exception) { owner = "pid " + pid; }
        }
        return "foreground " + owner + ", lock timeout " + timeout + (lastSet ? "" : " (set to 0 failed)") + ", idle " + idle / 1000 + " s";
    }

    // An invisible 1x1 tool window on its own thread that takes focus and then lets any process take focus,
    // so komorebi's AllowSetForegroundWindow succeeds. Nothing is drawn and no input is faked.
    public static Holder TakeForeground()
    {
        Holder h = new Holder();
        h.Start();
        return h;
    }

    public class Holder : IDisposable
    {
        public bool Got;
        Form form;
        readonly ManualResetEvent ready = new ManualResetEvent(false);

        public void Start()
        {
            Thread t = new Thread(delegate ()
            {
                form = new InvisibleForm();
                form.Shown += delegate
                {
                    IntPtr me = form.Handle;
                    IntPtr fg = GetForegroundWindow();
                    uint pid;
                    uint fgThread = fg == IntPtr.Zero ? 0 : GetWindowThreadProcessId(fg, out pid);
                    uint myThread = GetCurrentThreadId();
                    bool attached = fgThread != 0 && fgThread != myThread && AttachThreadInput(myThread, fgThread, true);
                    BringWindowToTop(me);
                    SetForegroundWindow(me);
                    if (attached) AttachThreadInput(myThread, fgThread, false);
                    Got = GetForegroundWindow() == me;
                    AllowSetForegroundWindow(0xFFFFFFFF); // ASFW_ANY
                    ready.Set();
                };
                Application.Run(form);
            });
            t.SetApartmentState(ApartmentState.STA);
            t.IsBackground = true;
            t.Start();
            ready.WaitOne(5000);
        }

        public void Dispose()
        {
            try { if (form != null) form.BeginInvoke((MethodInvoker)delegate { form.Close(); }); } catch (Exception) { }
        }
    }

    class InvisibleForm : Form
    {
        public InvisibleForm()
        {
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            StartPosition = FormStartPosition.Manual;
            Location = new Point(0, 0);
            Size = new Size(1, 1);
            Opacity = 0; // layered and fully transparent: never visible
        }

        protected override CreateParams CreateParams
        {
            get { CreateParams cp = base.CreateParams; cp.ExStyle |= 0x80 /* WS_EX_TOOLWINDOW */; return cp; }
        }
    }
}
