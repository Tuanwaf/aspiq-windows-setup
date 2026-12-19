# Hyprland-style sliding workspace switches for komorebi: the windows slide, the wallpaper stays still.
#
# Alt+1..5 are taken from whkd and handled here: the current workspace is captured and shown in a cover over the work
# area (the screen inside the YASB frame), komorebi switches workspace behind the cover, the new workspace is captured
# (the cover is excluded from captures). Each capture is cut down to the windows on it (and komorebi's borders), so over
# the still wallpaper only the windows slide across, with a soft shadow; a higher workspace comes in from the right.
# Then the cover goes and the real workspace is there. Drawn with WPF, on the GPU. A workspace seen before starts
# sliding at once with its last picture, which is swapped for a fresh one once its windows have drawn.
#
# Runs at login from HKCU\...\Run ("WorkspaceSlide"). Usage:
#   workspace-slide.ps1                 run (one copy at a time)
#   workspace-slide.ps1 -Style instant  switch without the animation, like komorebi does
#                                       (the "style" file next to this script, which the YASB komorebi panel's toggle
#                                       writes, overrides it: "slide" or "instant", read on each switch)
#   workspace-slide.ps1 -Stop           stop it (put Alt+1..5 back in whkdrc to switch without it)
#   workspace-slide.ps1 -SelfTest       check the cover is left out of screen captures, then exit
param(
    [ValidateSet('slide', 'instant')][string]$Style = 'slide',
    [int]$Duration = 300,        # length of the pan, ms
    [int]$Settle = 45,           # wait for the new workspace's windows to draw, ms
    [double]$Zoom = 0,           # how far the workspaces shrink mid-pan (0.07 = 7%); 0 = no zoom
    [int]$Gap = 0,               # extra space between the two workspaces, px
    [int]$Radius = 8,            # the windows' corners, px (Windows 11 rounds them by 8)
    [int]$Workspaces = 5,
    [switch]$Stop,
    [switch]$SelfTest
)

Add-Type -AssemblyName PresentationFramework, PresentationCore, WindowsBase, System.Xaml, System.Drawing, System.Windows.Forms
$refs = @(
    [System.Windows.Forms.Screen].Assembly.Location,
    [System.Windows.Window].Assembly.Location,
    [System.Windows.Media.Visual].Assembly.Location,
    [System.Windows.Threading.Dispatcher].Assembly.Location,
    [System.Xaml.XamlReader].Assembly.Location,
    [System.Drawing.Bitmap].Assembly.Location
)

Add-Type -ReferencedAssemblies $refs @"
using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Media.Imaging;
using System.Windows.Shapes;
using System.Windows.Threading;
using Microsoft.Win32;

public class WorkspaceSlide {
    [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr h, int id, uint mod, uint vk);
    [DllImport("user32.dll")] static extern bool SetWindowDisplayAffinity(IntPtr h, uint affinity);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int index);
    [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr h, int index, int value);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] static extern bool SystemParametersInfo(uint action, uint param, ref RECT r, uint ini);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr dst, int x, int y, int w, int h, IntPtr src, int sx, int sy, uint rop);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h, IntPtr dc);
    [DllImport("dwmapi.dll")] static extern int DwmFlush();
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr l);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int max);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out int value, int size);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT value, int size);

    [StructLayout(LayoutKind.Sequential)] struct RECT { public int left, top, right, bottom; }

    const uint MOD_ALT = 1, MOD_NOREPEAT = 0x4000, WDA_EXCLUDEFROMCAPTURE = 0x11, SPI_GETWORKAREA = 0x30;
    const int WM_HOTKEY = 0x312, GWL_EXSTYLE = -20;

    readonly bool slide;
    readonly double duration, zoom, gap, radius;
    readonly int settle, count;

    Window win;
    Canvas stage;
    Image wallpaper;
    Border from, to;
    TranslateTransform pan;
    ScaleTransform scale;
    IntPtr hwnd;
    string wallpaperPath;
    bool busy;
    int dir;
    double w, h;
    Stopwatch clock;

    public WorkspaceSlide(bool slide, double duration, int settle, double zoom, double gap, double radius, int count) {
        this.slide = slide; this.duration = duration; this.settle = settle; this.zoom = zoom;
        this.gap = gap; this.radius = radius; this.count = count;
    }

    public static void DpiAware() { SetProcessDPIAware(); }

    static Int32Rect WorkArea() {
        var r = new RECT();
        SystemParametersInfo(SPI_GETWORKAREA, 0, ref r, 0);
        return new Int32Rect(r.left, r.top, r.right - r.left, r.bottom - r.top);
    }

    [StructLayout(LayoutKind.Sequential)]
    struct BITMAPINFOHEADER {
        public int biSize, biWidth, biHeight; public short biPlanes, biBitCount;
        public int biCompression, biSizeImage, biXPelsPerMeter, biYPelsPerMeter, biClrUsed, biClrImportant;
    }
    [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr dc, ref BITMAPINFOHEADER info, uint usage, out IntPtr bits, IntPtr section, uint offset);
    [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc, IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);

    // One reusable top-down 32-bit DIB the size of the work area: the screen is copied into it, then straight into a
    // WPF bitmap, with no conversions in between
    IntPtr grabDC = IntPtr.Zero, grabBitmap = IntPtr.Zero, grabBits = IntPtr.Zero;
    int grabW, grabH;

    BitmapSource Grab(Int32Rect area) {
        if (grabDC == IntPtr.Zero || grabW != area.Width || grabH != area.Height) {
            if (grabDC != IntPtr.Zero) { DeleteDC(grabDC); DeleteObject(grabBitmap); }
            var info = new BITMAPINFOHEADER { biSize = 40, biWidth = area.Width, biHeight = -area.Height, biPlanes = 1, biBitCount = 32 };
            grabDC = CreateCompatibleDC(IntPtr.Zero);
            grabBitmap = CreateDIBSection(grabDC, ref info, 0, out grabBits, IntPtr.Zero, 0);
            SelectObject(grabDC, grabBitmap);
            grabW = area.Width; grabH = area.Height;
        }
        // BitBlt with CAPTUREBLT, so layered windows such as komorebi's borders are in it
        IntPtr screen = GetDC(IntPtr.Zero);
        BitBlt(grabDC, 0, 0, area.Width, area.Height, screen, area.X, area.Y, 0x00CC0020 | 0x40000000);
        ReleaseDC(IntPtr.Zero, screen);
        int stride = area.Width * 4;
        var bitmap = new WriteableBitmap(area.Width, area.Height, 96, 96, PixelFormats.Bgr32, null);
        bitmap.WritePixels(new Int32Rect(0, 0, area.Width, area.Height), grabBits, stride * area.Height, stride);
        bitmap.Freeze();
        return bitmap;
    }

    // A workspace's picture and the shape of its windows on it, in WPF units of the cover
    class Shot { public BitmapSource Image; public Geometry Windows; }

    // The last picture of each workspace, so a switch to one seen before can start sliding at once
    readonly System.Collections.Generic.Dictionary<int, Shot> seen = new System.Collections.Generic.Dictionary<int, Shot>();

    static readonly string[] shellClasses = { "Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd" };
    readonly System.Collections.Generic.Dictionary<uint, string> processNames = new System.Collections.Generic.Dictionary<uint, string>();

    string ProcessName(uint pid) {
        string name;
        if (processNames.TryGetValue(pid, out name)) return name;
        try { name = Process.GetProcessById((int)pid).ProcessName.ToLowerInvariant(); } catch { name = ""; }
        processNames[pid] = name;
        return name;
    }

    // The visible, uncloaked windows over the work area (komorebi's borders too, but not the desktop, the taskbar,
    // YASB's frame or this cover), as rounded rectangles relative to the area
    Geometry WindowShapes(Int32Rect area, double sx, double sy) {
        var shapes = new GeometryGroup { FillRule = FillRule.Nonzero };
        uint self = (uint)Process.GetCurrentProcess().Id;
        var cls = new System.Text.StringBuilder(64);
        EnumWindows((h, l) => {
            if (h == hwnd || !IsWindowVisible(h) || IsIconic(h)) return true;
            int cloaked;
            if (DwmGetWindowAttribute(h, 14, out cloaked, 4) == 0 && cloaked != 0) return true;
            RECT r;
            if (DwmGetWindowAttribute(h, 9, out r, 16) != 0) return true;   // the visible frame, without shadows
            int x1 = Math.Max(r.left, area.X), y1 = Math.Max(r.top, area.Y);
            int x2 = Math.Min(r.right, area.X + area.Width), y2 = Math.Min(r.bottom, area.Y + area.Height);
            if (x2 - x1 < 2 || y2 - y1 < 2) return true;
            cls.Clear(); GetClassName(h, cls, 64);
            if (Array.IndexOf(shellClasses, cls.ToString()) >= 0) return true;
            uint pid; GetWindowThreadProcessId(h, out pid);
            if (pid == self || ProcessName(pid) == "yasb") return true;
            shapes.Children.Add(new RectangleGeometry(
                new Rect((x1 - area.X) * sx, (y1 - area.Y) * sy, (x2 - x1) * sx, (y2 - y1) * sy), radius, radius));
            return true;
        }, IntPtr.Zero);
        shapes.Freeze();
        return shapes;
    }

    Shot Take(Int32Rect area) {
        var source = PresentationSource.FromVisual(win);
        double sx = source != null ? source.CompositionTarget.TransformFromDevice.M11 : 1.0;
        double sy = source != null ? source.CompositionTarget.TransformFromDevice.M22 : 1.0;
        return new Shot { Windows = WindowShapes(area, sx, sy), Image = Grab(area) };
    }

    void Put(Border pane, Shot shot) {
        var inner = (Border)pane.Child;
        inner.Background = shot == null ? null : new ImageBrush(shot.Image) { Stretch = Stretch.Fill };
        inner.Clip = shot == null ? null : shot.Windows;
    }

    static string Komorebic(string args) {
        var info = new ProcessStartInfo("komorebic", args) {
            UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true
        };
        using (var p = Process.Start(info)) {
            string output = p.StandardOutput.ReadToEnd();
            p.WaitForExit(3000);
            return output.Trim();
        }
    }

    // A pane: the outer border casts the shadow of what the inner one shows, its picture cut to the windows' shapes
    Border Screen() {
        return new Border {
            Child = new Border(),
            Effect = new DropShadowEffect { BlurRadius = 28, ShadowDepth = 0, Opacity = 0, Color = Colors.Black }
        };
    }

    void Build() {
        stage = new Canvas { ClipToBounds = true, Background = Brushes.Black };
        wallpaper = new Image { Stretch = Stretch.UniformToFill };
        // Kept for layout; the wallpaper shows as it is
        var dim = new Rectangle { Fill = Brushes.Transparent };
        var strip = new Canvas();
        from = Screen();
        to = Screen();
        strip.Children.Add(from);
        strip.Children.Add(to);
        pan = new TranslateTransform();
        scale = new ScaleTransform();
        var moves = new TransformGroup();
        moves.Children.Add(pan);
        moves.Children.Add(scale);
        strip.RenderTransform = moves;
        stage.Children.Add(wallpaper);
        stage.Children.Add(dim);
        stage.Children.Add(strip);
        stage.Tag = dim;

        win = new Window {
            WindowStyle = WindowStyle.None, ResizeMode = ResizeMode.NoResize, ShowInTaskbar = false,
            Topmost = true, ShowActivated = false, Background = Brushes.Black, Content = stage,
            WindowStartupLocation = WindowStartupLocation.Manual, Left = -32000, Top = -32000, Width = 10, Height = 10
        };
        hwnd = new WindowInteropHelper(win).EnsureHandle();
        // tool window (komorebi and Alt+Tab leave it alone), no activation, clicks pass through
        SetWindowLong(hwnd, GWL_EXSTYLE, GetWindowLong(hwnd, GWL_EXSTYLE) | 0x80 | 0x08000000 | 0x20);
        SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        HwndSource.FromHwnd(hwnd).AddHook(Hook);
    }

    // The focused workspace, checked in the background four times a second (switches by other means are seen too)
    volatile int known = -1;

    void Watch() {
        var t = new Thread(() => {
            // At logon, leave komorebi alone until it runs, answers and has settled: questions while it starts can lock it up
            int first;
            while (Process.GetProcessesByName("komorebi").Length == 0 ||
                   !int.TryParse(Komorebic("query focused-workspace-index"), out first))
                Thread.Sleep(2000);
            Thread.Sleep(10000);
            while (true) {
                int i;
                if (!busy && int.TryParse(Komorebic("query focused-workspace-index"), out i)) known = i;
                Thread.Sleep(250);
            }
        }) { IsBackground = true };
        t.Start();
    }

    // A press that came during a slide, for when it ends (-1: none); hurryFrom is where the slide was then (-1: not
    // hurrying), and it covers the rest in 80 ms
    int pending = -1;
    double hurryFrom = -1;
    Stopwatch hurryClock;
    const double hurryMs = 80;
    // Set once komorebi has switched; a slide doesn't uncover the screen before that
    readonly ManualResetEvent focused = new ManualResetEvent(true);
    // Counts switches, so a late fresh picture of an earlier one is dropped
    int switchId;

    void Begin(int target) {
        busy = true;
        pending = -1;
        hurryFrom = -1;
        try { if (!Switch(target)) Done(); }
        catch (Exception ex) { Console.Error.WriteLine(ex); focused.Set(); Finish(); }
    }

    // A switch ended: the next press if one came meanwhile, else nothing more to do
    void Done() {
        busy = false;
        int next = pending;
        pending = -1;
        if (next >= 0 && next != known) Begin(next);
    }

    public void Start() {
        Build();
        Watch();
        for (int i = 0; i < count && i < 9; i++)
            if (!RegisterHotKey(hwnd, i + 1, MOD_ALT | MOD_NOREPEAT, (uint)(0x31 + i)))
                Console.Error.WriteLine("Alt+" + (i + 1) + " is taken by another app");
    }

    IntPtr Hook(IntPtr h, int msg, IntPtr wParam, IntPtr lParam, ref bool handled) {
        if (msg == WM_HOTKEY) {
            handled = true;
            int target = wParam.ToInt32() - 1;
            if (busy) {
                // Pressed during a slide: remembered (the last press wins), and the slide hurries to its end
                pending = target;
                if (hurryFrom < 0 && clock != null) {
                    hurryFrom = Math.Min(1.0, clock.Elapsed.TotalMilliseconds / duration);
                    hurryClock = Stopwatch.StartNew();
                }
            } else {
                Begin(target);
            }
        }
        return IntPtr.Zero;
    }

    void LoadWallpaper() {
        string path = Registry.GetValue(@"HKEY_CURRENT_USER\Control Panel\Desktop", "WallPaper", "") as string;
        if (path == wallpaperPath) return;
        wallpaperPath = path;
        wallpaper.Source = null;
        if (string.IsNullOrEmpty(path) || !File.Exists(path)) return;
        try {
            var img = new BitmapImage();
            img.BeginInit();
            img.CacheOption = BitmapCacheOption.OnLoad;
            img.UriSource = new Uri(path);
            img.EndInit();
            img.Freeze();
            wallpaper.Source = img;
        } catch { }
    }

    void Layout(Int32Rect area) {
        // The process is DPI aware and WPF works in 96-dpi units: convert the pixel area
        var source = PresentationSource.FromVisual(win);
        double sx = source != null ? source.CompositionTarget.TransformFromDevice.M11 : 1.0;
        double sy = source != null ? source.CompositionTarget.TransformFromDevice.M22 : 1.0;
        win.Left = area.X * sx; win.Top = area.Y * sy;
        win.Width = area.Width * sx; win.Height = area.Height * sy;
        w = win.Width; h = win.Height;
        // The wallpaper fills the whole screen, as Windows draws it, so the cover shows the part inside the frame
        var screen = System.Windows.Forms.Screen.PrimaryScreen.Bounds;
        wallpaper.Width = screen.Width * sx; wallpaper.Height = screen.Height * sy;
        Canvas.SetLeft(wallpaper, (screen.X - area.X) * sx);
        Canvas.SetTop(wallpaper, (screen.Y - area.Y) * sy);
        object style = Registry.GetValue(@"HKEY_CURRENT_USER\Control Panel\Desktop", "WallpaperStyle", "10");
        string fit = style == null ? "10" : style.ToString();
        wallpaper.Stretch = fit == "2" ? Stretch.Fill : fit == "6" ? Stretch.Uniform : fit == "0" ? Stretch.None : Stretch.UniformToFill;
        var dim = (Rectangle)stage.Tag;
        dim.Width = w; dim.Height = h;
        from.Width = to.Width = w;
        from.Height = to.Height = h;
        scale.CenterX = w / 2; scale.CenterY = h / 2;
    }

    void Frame(double t) {
        // The pan eases out; the zoom (when on) dips in the middle and comes back, like stepping back to look across
        double p = 1 - Math.Pow(1 - t, 3);   // ease out: moves at once, settles gently
        double dip = Math.Sin(Math.PI * t);
        double s = 1 - zoom * dip;
        pan.X = -dir * p * (w + gap);
        scale.ScaleX = scale.ScaleY = s;
        ((DropShadowEffect)from.Effect).Opacity = 0.45 * dip;
        ((DropShadowEffect)to.Effect).Opacity = 0.45 * dip;
    }

    // The switch style chosen in the YASB komorebi panel: "instant" or "slide" in the style file next to this script,
    // read on each switch; without the file, -Style decides
    public static string StylePath;

    bool Sliding() {
        try {
            if (StylePath != null && File.Exists(StylePath)) return File.ReadAllText(StylePath).Trim() != "instant";
        } catch { }
        return slide;
    }

    // Returns false when there was nothing to animate
    bool Switch(int target) {
        // Remembered by the background check, so a keypress doesn't wait for komorebic
        int current = known;
        if (target == current) return false;
        if (!Sliding() || current < 0) { Komorebic("focus-workspace " + target); return false; }

        var area = WorkArea();
        LoadWallpaper();
        dir = target > current ? 1 : -1;
        Layout(area);
        var now = Take(area);
        seen[current] = now;
        Put(from, now);
        Shot before;
        bool remembered = seen.TryGetValue(target, out before) && before.Image.PixelWidth == area.Width && before.Image.PixelHeight == area.Height;
        Put(to, remembered ? before : null);
        Canvas.SetLeft(from, 0);
        Canvas.SetLeft(to, dir * (w + gap));
        Frame(0);

        // Cover the screen with the old workspace, drawn before anything changes under it (when slides follow each
        // other it is already covered, showing this one)
        win.Show();
        win.Dispatcher.Invoke(DispatcherPriority.Render, new Action(() => { }));
        DwmFlush();
        known = target;
        int id = ++switchId;

        if (remembered) {
            // Seen before: slide at once with its last picture, switch behind the cover meanwhile, and put in a fresh
            // picture as soon as its windows have drawn (the same unless something on it changed)
            focused.Reset();
            clock = Stopwatch.StartNew();
            CompositionTarget.Rendering += Tick;
            ThreadPool.QueueUserWorkItem(_ => {
                try { Komorebic("focus-workspace " + target); } finally { focused.Set(); }
                Thread.Sleep(settle);
                win.Dispatcher.BeginInvoke(DispatcherPriority.Send, new Action(() => {
                    if (!win.IsVisible || id != switchId) return;
                    var fresh = Take(area);
                    seen[target] = fresh;
                    Put(to, fresh);
                }));
            });
            return true;
        }

        // First visit: switch, wait for its windows, picture it, then slide
        Komorebic("focus-workspace " + target);
        Thread.Sleep(settle);
        var first = Take(area);
        seen[target] = first;
        Put(to, first);
        clock = Stopwatch.StartNew();
        CompositionTarget.Rendering += Tick;
        return true;
    }

    void Tick(object sender, EventArgs e) {
        double t = Math.Min(1.0, clock.Elapsed.TotalMilliseconds / duration);
        if (hurryFrom >= 0)
            t = Math.Max(t, hurryFrom + (1 - hurryFrom) * Math.Min(1.0, hurryClock.Elapsed.TotalMilliseconds / hurryMs));
        Frame(t);
        if (t >= 1.0) {
            CompositionTarget.Rendering -= Tick;
            // Let the last frame reach the screen, then go on to the next press, or uncover the real workspace
            win.Dispatcher.BeginInvoke(DispatcherPriority.Background, new Action(() => {
                focused.WaitOne(1500);
                if (pending >= 0 && pending != known) {
                    // The next slide starts from here: the cover stays, showing where this one ended
                    Put(from, null);
                    Put(to, null);
                    Done();
                } else {
                    Finish();
                }
            }));
        }
    }

    void Finish() {
        DwmFlush();
        win.Hide();
        Put(from, null);
        Put(to, null);
        Done();
    }

    // Shows the cover in magenta and captures the screen under it: the cover must not be in the capture
    public bool SelfTest() {
        Build();
        var area = WorkArea();
        Layout(area);
        from.Background = Brushes.Magenta;
        Canvas.SetLeft(from, 0);
        Frame(0);
        win.Show();
        win.Dispatcher.Invoke(DispatcherPriority.Render, new Action(() => { }));
        DwmFlush(); DwmFlush();
        Thread.Sleep(150);
        var shot = Grab(area);
        var pixel = new byte[4];
        shot.CopyPixels(new Int32Rect(area.Width / 2, area.Height / 2, 1, 1), pixel, 4, 0);
        win.Hide();
        // BGRA: magenta is 255, 0, 255
        from.Background = null;
        bool pass = !(pixel[0] > 240 && pixel[1] < 15 && pixel[2] > 240);
        var shapes = (GeometryGroup)WindowShapes(area, 1.0, 1.0);
        Console.WriteLine("Windows that would slide now: " + shapes.Children.Count);
        foreach (var g in shapes.Children) Console.WriteLine("  " + g.Bounds);
        return pass;
    }
}
"@

[WorkspaceSlide]::DpiAware()
[WorkspaceSlide]::StylePath = Join-Path $PSScriptRoot 'style'

$self = $PID
$others = Get-CimInstance Win32_Process -Filter "Name = 'powershell.exe'" |
    Where-Object { $_.ProcessId -ne $self -and $_.CommandLine -match 'workspace-slide\.ps1' -and $_.CommandLine -notmatch '-Stop|-SelfTest' }

if ($Stop) { $others | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }; return }

$app = New-Object WorkspaceSlide ($Style -eq 'slide'), $Duration, $Settle, $Zoom, $Gap, $Radius, $Workspaces
if ($SelfTest) { if ($app.SelfTest()) { 'PASS: the cover is left out of captures' } else { 'FAIL: the cover shows in captures' }; return }
if ($others) { return }   # already running

$app.Start()
$dispatcherFrame = New-Object System.Windows.Threading.DispatcherFrame
[System.Windows.Threading.Dispatcher]::PushFrame($dispatcherFrame)
