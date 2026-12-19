using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

// No arguments: small control window (normal user) that triggers the admin scheduled tasks.
// /start, /stop, /restart: do the work; these are what the scheduled tasks run as admin.
// Covers komorebi, whkd and YASB. YASB is started through Explorer so it runs as the normal user, not as admin:
// an elevated YASB would start every app opened from its launcher or taskbar as admin too.
static class Program
{
    const string Bin = @"C:\Program Files\komorebi\bin";
    const string WhkdBin = @"C:\Program Files\whkd\bin";
    static readonly string YasbDir = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"Programs\YASB");
    // Diagnostics: control.log has each step; komorebi.log has komorebi's own output (it writes no log file itself)
    static readonly string LogDir = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "KomorebiControl");

    [STAThread]
    static int Main(string[] args)
    {
        if (args.Length == 0)
        {
            Application.EnableVisualStyles();
            Application.Run(new ControlForm());
            return 0;
        }
        Environment.SetEnvironmentVariable("PATH", Bin + ";" + WhkdBin + ";" + Environment.GetEnvironmentVariable("PATH"));
        Log(args[0]);
        switch (args[0])
        {
            case "/start":
                // At logon komorebi sometimes comes up without answering; restart it once rather than wait for the watchdog
                if (Start() == 0) return 0;
                Stop();
                return Start();
            case "/stop": return Stop();
            case "/restart": Stop(); return Start();
        }
        return 2;
    }

    public static bool IsRunning(string name)
    {
        Process[] found = Process.GetProcessesByName(name);
        foreach (Process p in found) p.Dispose();
        return found.Length > 0;
    }

    // Runs a program hidden; true if it exits within the time with code 0
    static bool Run(string file, string arguments, int timeoutMs)
    {
        ProcessStartInfo info = new ProcessStartInfo(file, arguments);
        info.UseShellExecute = false;
        info.CreateNoWindow = true;
        info.WorkingDirectory = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        try
        {
            using (Process p = Process.Start(info))
            {
                if (p.WaitForExit(timeoutMs)) return p.ExitCode == 0;
                try { p.Kill(); } catch (Exception) { }
                return false;
            }
        }
        catch (Exception) { return false; } // not installed
    }

    // Starts a long-running program with no console window and doesn't wait for it
    static void Launch(string file, string arguments = "")
    {
        ProcessStartInfo info = new ProcessStartInfo(file, arguments);
        info.UseShellExecute = false;
        info.CreateNoWindow = true;
        info.WorkingDirectory = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        try { using (Process.Start(info)) { } }
        catch (Exception) { } // not installed
    }

    static bool Komorebic(string arguments, int timeoutMs)
    {
        return Run(Bin + @"\komorebic-no-console.exe", arguments, timeoutMs);
    }

    // komorebic-no-console always exits 0, so it can't tell whether komorebi answers; komorebic.exe can
    // (CreateNoWindow keeps its console hidden)
    static bool Answers(int timeoutMs)
    {
        return Run(Bin + @"\komorebic.exe", "state", timeoutMs);
    }

    static bool WaitFor(Func<bool> condition, int timeoutMs)
    {
        Stopwatch timer = Stopwatch.StartNew();
        while (timer.ElapsedMilliseconds < timeoutMs)
        {
            if (condition()) return true;
            Thread.Sleep(200);
        }
        return condition();
    }

    static int Start()
    {
        // Started directly, not with "komorebic start --whkd": that goes through a PowerShell console, and with
        // Windows Terminal as the default terminal it seemed to hang at logon until a terminal was opened
        if (!IsRunning("komorebi"))
        {
            // through a hidden cmd so its output lands in komorebi.log
            string log = Path.Combine(LogDir, "komorebi.log");
            // workspace-slide queries it 4 times a second, so keep only this run and the one before
            try { if (File.Exists(log)) File.Copy(log, log + ".old", true); File.Delete(log); } catch (Exception) { }
            // komorebi exits at once with "failed call to AllowSetForegroundWindow" when it isn't allowed to take
            // focus, which a process started by Task Scheduler often isn't. At logon something sets the session's
            // foreground lock timeout to 2147483647 (never expires), so even an idle user doesn't help.
            // 1. Set that timeout to 0 (komorebi itself sets it to 0 anyway, but only after the check that fails).
            // 2. If it still dies: take focus with an invisible window, allow any process to take focus, relaunch.
            for (int attempt = 1; attempt <= 6 && !IsRunning("komorebi"); attempt++)
            {
                Fg.SetLockTimeout(0);
                Fg.Holder holder = attempt == 1 ? null : Fg.TakeForeground();
                Log("attempt " + attempt + ": " + Fg.Describe() + (holder == null ? "" : ", took focus " + holder.Got));
                try { File.AppendAllText(log, "==== " + DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss") + " start, attempt " + attempt + Environment.NewLine); } catch (Exception) { }
                Launch(Path.Combine(Environment.SystemDirectory, "cmd.exe"),
                    "/c \"\"" + Bin + "\\komorebi.exe\" >> \"" + log + "\" 2>&1\"");
                WaitFor(delegate { return IsRunning("komorebi"); }, 3000);
                Thread.Sleep(3000); // it gives up on AllowSetForegroundWindow within this time
                if (holder != null) holder.Dispose();
                if (!IsRunning("komorebi")) { Log("komorebi exited right after starting"); Thread.Sleep(2000); }
            }
        }
        // whkd only once komorebi runs: whkd without komorebi makes the watchdog run Restart on top of this
        if (IsRunning("komorebi") && !IsRunning("whkd")) Launch(WhkdBin + @"\whkd.exe");
        bool ok = WaitFor(delegate { return IsRunning("komorebi") && IsRunning("whkd"); }, 10000);
        Log("running: komorebi " + IsRunning("komorebi") + ", whkd " + IsRunning("whkd"));
        // YASB starting while komorebi is still starting can lock both up, so YASB starts only once komorebi answers
        if (!WaitFor(delegate { return Answers(3000); }, 20000)) { Log("komorebi did not answer within 20 s (running " + IsRunning("komorebi") + ")"); return 1; }
        Thread.Sleep(1000); // and has settled
        if (!Answers(3000)) { Log("komorebi stopped answering after 1 s"); return 1; }
        Log("komorebi answers");
        if (!IsRunning("yasb"))
        {
            // Explorer starts it as the signed-in user, unelevated
            Run(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "explorer.exe"),
                "\"" + Path.Combine(YasbDir, "yasb.exe") + "\"", 5000);
            ok &= WaitFor(delegate { return IsRunning("yasb"); }, 10000);
        }
        Log("start done, yasb " + IsRunning("yasb") + ", result " + (ok ? 0 : 1));
        return ok ? 0 : 1;
    }

    static void Log(string message)
    {
        try
        {
            Directory.CreateDirectory(LogDir);
            string path = Path.Combine(LogDir, "control.log");
            File.AppendAllText(path, DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss") + "  " + message + Environment.NewLine);
        }
        catch (Exception) { }
    }

    static int Stop()
    {
        // YASB first: it closes its own scripts; if it doesn't go, it's ended with them
        if (IsRunning("yasb")) Run(Path.Combine(YasbDir, "yasbc.exe"), "stop", 10000);
        if (!WaitFor(delegate { return !IsRunning("yasb"); }, 8000))
            KillTree("yasb");

        if (IsRunning("komorebi")) Komorebic("stop --whkd", 10000);
        if (!WaitFor(delegate { return !IsRunning("komorebi"); }, 8000))
        {
            Kill("komorebi");
            Komorebic("restore-windows", 10000); // bring back windows hidden on other workspaces
        }
        Kill("whkd");
        Log("stopped: komorebi " + IsRunning("komorebi") + ", whkd " + IsRunning("whkd") + ", yasb " + IsRunning("yasb"));
        return IsRunning("komorebi") || IsRunning("whkd") || IsRunning("yasb") ? 1 : 0;
    }

    static void Kill(string name)
    {
        foreach (Process p in Process.GetProcessesByName(name))
        {
            try { p.Kill(); p.WaitForExit(3000); }
            catch (Exception) { } // already exited
            finally { p.Dispose(); }
        }
    }

    // A process and every process it started
    static void KillTree(string name)
    {
        foreach (Process p in Process.GetProcessesByName(name))
        {
            Run("taskkill.exe", "/f /t /pid " + p.Id, 10000);
            p.Dispose();
        }
    }
}

// Foreground (focus) permission helpers for launching komorebi; see Program.Start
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

class ControlForm : Form
{
    readonly Label status = new Label();
    readonly Button restart = new Button();
    readonly Button stop = new Button();
    readonly System.Windows.Forms.Timer timer = new System.Windows.Forms.Timer();

    public ControlForm()
    {
        Text = "Komorebi Control";
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Font = new Font("Segoe UI", 10f);
        BackColor = Color.FromArgb(32, 32, 32);
        ForeColor = Color.White;
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = false;
        TopMost = true;
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(380, 116);

        status.SetBounds(16, 14, 348, 26);
        Style(restart, 16, "Restart");
        Style(stop, 196, "Stop");
        restart.Click += delegate { RunTask("Restart"); };
        stop.Click += delegate { RunTask("Stop"); };
        Controls.AddRange(new Control[] { status, restart, stop });

        timer.Interval = 700;
        timer.Tick += delegate { UpdateStatus(); };
        timer.Start();
        UpdateStatus();
    }

    void Style(Button b, int x, string text)
    {
        b.Text = text;
        b.SetBounds(x, 54, 168, 44);
        b.FlatStyle = FlatStyle.Flat;
        b.BackColor = Color.FromArgb(55, 55, 55);
        b.FlatAppearance.BorderColor = Color.Gray;
    }

    static string State(string name)
    {
        return Program.IsRunning(name) ? "on" : "off";
    }

    void UpdateStatus()
    {
        bool k = Program.IsRunning("komorebi");
        status.Text = "komorebi: " + State("komorebi") + "     whkd: " + State("whkd") + "     yasb: " + State("yasb");
        restart.Text = k ? "Restart" : "Start";
        stop.Enabled = k || Program.IsRunning("whkd") || Program.IsRunning("yasb");
    }

    void RunTask(string name)
    {
        ProcessStartInfo info = new ProcessStartInfo("schtasks.exe", "/run /tn \"\\Komorebi\\" + name + "\"");
        info.UseShellExecute = false;
        info.CreateNoWindow = true;
        using (Process p = Process.Start(info))
        {
            p.WaitForExit();
            if (p.ExitCode != 0)
                MessageBox.Show(this, "Could not run the \"" + name + "\" task (code " + p.ExitCode + ").", Text);
        }
    }
}
