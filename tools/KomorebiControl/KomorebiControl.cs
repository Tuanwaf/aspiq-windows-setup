using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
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
        switch (args[0])
        {
            case "/start": return Start();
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

    static bool Komorebic(string arguments, int timeoutMs)
    {
        return Run(Bin + @"\komorebic-no-console.exe", arguments, timeoutMs);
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
        Komorebic("start --whkd", 30000);
        bool ok = WaitFor(delegate { return IsRunning("komorebi") && IsRunning("whkd"); }, 10000);
        // YASB waits on komorebi as it starts, so it starts once komorebi answers
        WaitFor(delegate { return Komorebic("state", 3000); }, 15000);
        if (!IsRunning("yasb"))
        {
            // Explorer starts it as the signed-in user, unelevated
            Run(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "explorer.exe"),
                "\"" + Path.Combine(YasbDir, "yasb.exe") + "\"", 5000);
            ok &= WaitFor(delegate { return IsRunning("yasb"); }, 10000);
        }
        return ok ? 0 : 1;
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
