// YASB's TaskbarApps, natively: the taskbar-eligible top-level windows of a screen, grouped by app id (AUMID, else
// the program's path), after the pinned apps of YASB's pins.json (shared with YASB, same format). Events mark the
// list stale; it is rebuilt on the next prepare (EnumWindows is cheap).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

use windows::core::{Interface, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemServices::{SFGAO_FILESYSTEM, SFGAO_FOLDER};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub struct AppWindow {
    pub hwnd: isize,
    pub title: String,
    pub exe: String,
    pub active: bool,
    pub minimized: bool,
    pub cloaked: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub pinned: bool,
    /// For pinned apps: their shortcut, if pins.json names one
    pub shortcut: Option<String>,
    pub windows: Vec<AppWindow>,
}

impl App {
    pub fn active(&self) -> bool {
        self.windows.iter().any(|w| w.active)
    }
}

thread_local! {
    static STALE: Cell<bool> = const { Cell::new(true) };
    static HOOKED: Cell<bool> = const { Cell::new(false) };
    /// hwnd -> app id, worked out once per window
    static IDS: RefCell<HashMap<isize, String>> = RefCell::new(HashMap::new());
    /// shortcut path -> its target program, lower case
    static TARGETS: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn pins_path() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"YASB\services\taskbar\pins.json")
}

/// (id, title, shortcut) in pinned order.
pub fn pins() -> Vec<(String, String, Option<String>)> {
    let Ok(text) = std::fs::read_to_string(pins_path()) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    let apps = &v["pinned_apps"];
    v["pinned_order"]
        .as_array()
        .map(|order| {
            order
                .iter()
                .filter_map(|id| id.as_str())
                .map(|id| {
                    let a = &apps[id];
                    let title = a["title"].as_str().map(str::to_string).unwrap_or_else(|| id.rsplit(['\\', ':', '!']).next().unwrap_or(id).to_string());
                    (id.to_string(), title, a["shortcut_path"].as_str().map(str::to_string))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Moves a pinned app to `index` among the pins, rewriting pinned_order (everything else is kept).
pub fn move_pin(id: &str, index: usize) {
    let path = pins_path();
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&text) else { return };
    let Some(order) = v["pinned_order"].as_array_mut() else { return };
    let Some(from) = order.iter().position(|x| x.as_str() == Some(id)) else { return };
    let item = order.remove(from);
    order.insert(index.min(order.len()), item);
    if let Ok(s) = serde_json::to_string_pretty(&v) {
        let _ = std::fs::write(&path, s);
    }
    STALE.with(|s| s.set(true));
}

const PKEY_APPUSERMODEL_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };

unsafe fn window_aumid(h: HWND) -> Option<String> {
    let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
    let v = store.GetValue(&PKEY_APPUSERMODEL_ID).ok()?;
    let s = PropVariantToStringAlloc(&v).ok()?;
    let out = s.to_string().ok();
    CoTaskMemFree(Some(s.0 as *const _));
    out.filter(|s| !s.is_empty())
}

unsafe fn process_aumid(h: HWND) -> Option<String> {
    use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    use windows::Win32::System::Threading::*;
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    let r = GetApplicationUserModelId(p, &mut len, PWSTR(buf.as_mut_ptr()));
    let _ = CloseHandle(p);
    (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..len.saturating_sub(1) as usize]))
}

unsafe fn text(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = GetWindowTextW(h, &mut buf);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe fn class(h: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = GetClassNameW(h, &mut buf);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub unsafe fn cloaked(h: HWND) -> u32 {
    let mut v = 0u32;
    let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut _ as *mut _, 4);
    v
}

const IGNORED_CLASSES: [&str; 28] = [
    "Button",
    "Progman",
    "WorkerW",
    "SysHeader32",
    "DirectUIHWND",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "SysListView32",
    "DV2ControlHost",
    "SHELLDLL_DefView",
    "ForegroundStaging",
    "msctls_statusbar32",
    "#32768",
    "XamlExplorerHostIslandWindow_WASDK",
    "ApplicationManager_DesktopShellWindow",
    "Windows.Internal.Shell.TabProxyWindow",
    "Windows.UI.Input.InputSite.WindowClass",
    "Microsoft.UI.Content.PopupWindowSiteBridge",
    "Microsoft.UI.Content.DesktopChildSiteBridge",
    "Microsoft-Windows-Sts-ComponentHost-Elevated",
    "Windows.UI.Composition.DesktopWindowContentBridge",
    "StartMenuSizingFrame",
    "Shell_LightDismissOverlay",
    "ImmersiveBackgroundWindow",
    "SearchPane",
    "NativeHWNDHost",
    "Shell_CharmWindow",
    "ImmersiveLauncher",
];

/// YASB's is_taskbar_window.
unsafe fn eligible(h: HWND) -> bool {
    if !IsWindowVisible(h).as_bool() {
        return false;
    }
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
    let app = ex & WS_EX_APPWINDOW.0 != 0;
    if ex & WS_EX_TOOLWINDOW.0 != 0 && !app {
        return false;
    }
    if ex & WS_EX_NOACTIVATE.0 != 0 && !app {
        return false;
    }
    if !GetWindow(h, GW_OWNER).unwrap_or_default().0.is_null() && !app {
        return false;
    }
    if GetWindowTextLengthW(h) == 0 {
        return false;
    }
    let c = class(h);
    if IGNORED_CLASSES.contains(&c.as_str()) {
        return false;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == std::process::id() {
        return false;
    }
    // "ghost" pre-launched UWP frames: cloaked by the shell itself (komorebi's cloaking is kept)
    if c == "ApplicationFrameWindow" && cloaked(h) & DWM_CLOAKED_SHELL != 0 {
        return false;
    }
    if c == "Windows.UI.Core.CoreWindow" {
        return false;
    }
    let p: Vec<u16> = wide("ITaskList_Deleted");
    if !GetPropW(h, PCWSTR(p.as_ptr())).0.is_null() {
        return false;
    }
    true
}

unsafe fn app_id(h: HWND, exe: &str) -> String {
    let key = h.0 as isize;
    if let Some(id) = IDS.with(|m| m.borrow().get(&key).cloned()) {
        return id;
    }
    let id = match window_aumid(h).or_else(|| process_aumid(h)) {
        Some(a) => format!("aumid:{a}"),
        None if !exe.is_empty() => format!("path:{exe}"),
        None => format!("window:{key}"),
    };
    IDS.with(|m| m.borrow_mut().insert(key, id.clone()));
    id
}

/// The program a shortcut starts, lower case.
pub fn shortcut_target(lnk: &str) -> Option<String> {
    if let Some(t) = TARGETS.with(|m| m.borrow().get(lnk).cloned()) {
        return t;
    }
    let t = unsafe {
        (|| -> Option<String> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let file: IPersistFile = link.cast().ok()?;
            let w = wide(lnk);
            file.Load(PCWSTR(w.as_ptr()), STGM_READ).ok()?;
            let mut buf = [0u16; 1024];
            link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
            let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
            (n > 0).then(|| String::from_utf16_lossy(&buf[..n]).to_lowercase())
        })()
    };
    TARGETS.with(|m| m.borrow_mut().insert(lnk.to_string(), t.clone()));
    t
}

/// The pin a window's app belongs to: the same id, or the pin's program (path id or its shortcut's target).
fn pin_for<'a>(pins: &'a [(String, String, Option<String>)], id: &str, exe: &str) -> Option<&'a str> {
    let exe = exe.to_lowercase();
    pins.iter()
        .find(|(pid, _, lnk)| {
            pid == id
                || pid.strip_prefix("path:").is_some_and(|p| p.split('|').next().unwrap_or("").to_lowercase() == exe)
                || lnk.as_deref().and_then(shortcut_target).is_some_and(|t| t == exe)
        })
        .map(|p| p.0.as_str())
}

fn display_name(exe: &str) -> String {
    crate::foreground::file_description(exe).unwrap_or_else(|| {
        let n = exe.rsplit('\\').next().unwrap_or(exe);
        n.strip_suffix(".exe").or(n.strip_suffix(".EXE")).unwrap_or(n).to_string()
    })
}

/// Pinned apps, then running ones, with the windows on `screen`'s monitor.
pub fn list(screen: HMONITOR) -> Vec<App> {
    let pins = pins();
    let mut apps: Vec<App> = pins
        .iter()
        .map(|(id, title, lnk)| App { id: id.clone(), name: title.clone(), pinned: true, shortcut: lnk.clone(), windows: Vec::new() })
        .collect();
    let mut found: Vec<isize> = Vec::new();
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        (*(l.0 as *mut Vec<isize>)).push(h.0 as isize);
        TRUE
    }
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize));
        let fg = GetForegroundWindow();
        let fg_root = GetAncestor(fg, GA_ROOTOWNER);
        let mut seen = Vec::new();
        for h in found {
            let hw = HWND(h as *mut _);
            if !eligible(hw) || MonitorFromWindow(hw, MONITOR_DEFAULTTONEAREST) != screen {
                continue;
            }
            seen.push(h);
            let exe = crate::win::window_exe(h).unwrap_or_default();
            let id = app_id(hw, &exe);
            let w = AppWindow {
                hwnd: h,
                title: text(hw),
                exe: exe.clone(),
                active: hw == fg || hw == fg_root,
                minimized: IsIconic(hw).as_bool(),
                cloaked: cloaked(hw) != 0,
            };
            let key = pin_for(&pins, &id, &exe).map(str::to_string).unwrap_or(id);
            match apps.iter_mut().find(|a| a.id == key) {
                Some(a) => a.windows.push(w),
                None => apps.push(App { name: key.strip_prefix("aumid:").and_then(aumid_name).unwrap_or_else(|| display_name(&exe)), id: key, pinned: false, shortcut: None, windows: vec![w] }),
            }
        }
        IDS.with(|m| m.borrow_mut().retain(|h, _| seen.contains(h)));
    }
    apps
}

pub fn stale() -> bool {
    STALE.with(|s| s.replace(false))
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, h: HWND, id_object: i32, _: i32, _: u32, _: u32) {
    let top = event == EVENT_SYSTEM_FOREGROUND || (id_object == OBJID_WINDOW.0 && GetAncestor(h, GA_ROOT) == h);
    if top {
        STALE.with(|s| s.set(true));
        crate::host::notify();
    }
}

/// Watches windows coming, going, hiding, (un)cloaking, minimising, retitling and taking focus.
pub fn follow() {
    if HOOKED.with(|h| h.replace(true)) {
        return;
    }
    unsafe {
        let f = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        for (a, b) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ] {
            SetWinEventHook(a, b, None, Some(on_event), 0, 0, f);
        }
    }
}

/// YASB's launch: store/app-set AUMIDs through shell:AppsFolder, programs through their shortcut if they have one.
pub fn launch(app: &App) {
    let open = |file: &str, args: &str| unsafe {
        let (f, a, v) = (wide(file), wide(args), wide("open"));
        ShellExecuteW(None, PCWSTR(v.as_ptr()), PCWSTR(f.as_ptr()), if args.is_empty() { PCWSTR::null() } else { PCWSTR(a.as_ptr()) }, PCWSTR::null(), SW_SHOWNORMAL);
    };
    if let Some(a) = app.id.strip_prefix("aumid:") {
        open("explorer.exe", &format!("shell:AppsFolder\\{a}"));
    } else if let Some(lnk) = app.shortcut.as_deref().filter(|l| std::path::Path::new(l).exists()) {
        open(lnk, "");
    } else if let Some(p) = app.id.strip_prefix("path:") {
        let mut it = p.splitn(2, '|');
        open(it.next().unwrap_or(""), it.next().unwrap_or(""));
    } else if let Some(t) = app.id.strip_prefix("explorer:") {
        open("explorer.exe", t);
    } else if let Some(w) = app.windows.first() {
        open(&w.exe, "");
    }
}

/// YASB's activate: the foreground app's window minimises, a minimised one restores, else it comes to the front.
pub fn activate(hwnd: isize) {
    unsafe {
        let h = HWND(hwnd as *mut _);
        let base = GetAncestor(h, GA_ROOTOWNER);
        let base = if base.0.is_null() { h } else { base };
        let fg_root = GetAncestor(GetForegroundWindow(), GA_ROOTOWNER);
        let style = GetWindowLongPtrW(base, GWL_STYLE) as u32;
        if fg_root == base && style & WS_MINIMIZEBOX.0 != 0 && IsWindowEnabled(base).as_bool() {
            let _ = PostMessageW(base, WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0));
            return;
        }
        let target = GetLastActivePopup(base);
        crate::win::focus(if target.0.is_null() { base.0 as isize } else { target.0 as isize });
    }
}

/// The icon a shell item (a shortcut, a program or shell:AppsFolder\<aumid>) shows, `size` px, cached.
pub fn shell_icon(wic: &windows::Win32::Graphics::Imaging::IWICImagingFactory, name: &str, size: i32) -> Option<windows::Win32::Graphics::Imaging::IWICBitmapSource> {
    use windows::Win32::Graphics::Imaging::*;
    thread_local! {
        static CACHE: RefCell<HashMap<(String, i32), Option<IWICBitmapSource>>> = RefCell::new(HashMap::new());
    }
    let key = (name.to_string(), size);
    if let Some(c) = CACHE.with(|m| m.borrow().get(&key).cloned()) {
        return c;
    }
    let bmp = unsafe {
        (|| -> Option<IWICBitmapSource> {
            let w = wide(name);
            let item: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).ok()?;
            let hb = item.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
            let b = wic.CreateBitmapFromHBITMAP(hb, None, WICBitmapUsePremultipliedAlpha);
            let _ = DeleteObject(hb);
            let b = b.ok()?;
            let conv = wic.CreateFormatConverter().ok()?;
            conv.Initialize(&b, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut).ok()?;
            let copy = wic.CreateBitmapFromSource(&conv, WICBitmapCacheOnLoad).ok()?;
            copy.cast().ok()
        })()
    };
    CACHE.with(|m| m.borrow_mut().insert(key, bmp.clone()));
    bmp
}

/// An app's icon: pinned through its shortcut or AppsFolder entry, else its first window's.
pub fn app_icon(wic: &windows::Win32::Graphics::Imaging::IWICImagingFactory, app: &App) -> Option<windows::Win32::Graphics::Imaging::IWICBitmapSource> {
    // looked up at most every 5 s per app: drawing asks every frame, and a new image each time defeats the bitmap cache
    thread_local! {
        static ICONS: std::cell::RefCell<std::collections::HashMap<String, (std::time::Instant, Option<windows::Win32::Graphics::Imaging::IWICBitmapSource>)>> = Default::default();
    }
    let key = format!("{}|{}", app.id, app.windows.first().map(|w| w.hwnd).unwrap_or(0));
    if let Some(v) = ICONS.with(|m| m.borrow().get(&key).filter(|e| e.0.elapsed().as_secs() < 5).map(|e| e.1.clone())) {
        return v;
    }
    let v = app_icon_uncached(wic, app);
    ICONS.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() > 300 {
            m.clear();
        }
        m.insert(key, (std::time::Instant::now(), v.clone()));
    });
    v
}

fn app_icon_uncached(wic: &windows::Win32::Graphics::Imaging::IWICImagingFactory, app: &App) -> Option<windows::Win32::Graphics::Imaging::IWICBitmapSource> {
    let shell = if let Some(lnk) = app.shortcut.as_deref().filter(|l| std::path::Path::new(l).exists()) {
        Some(lnk.to_string())
    } else if let Some(a) = app.id.strip_prefix("aumid:") {
        Some(format!("shell:AppsFolder\\{a}"))
    } else {
        app.id.strip_prefix("path:").filter(|_| app.windows.is_empty()).map(|p| p.split('|').next().unwrap_or("").to_string())
    };
    shell
        .and_then(|s| shell_icon(wic, &s, 32))
        .or_else(|| app.windows.first().and_then(|w| crate::win::icon(wic, w.hwnd)))
}

fn edit_pins(f: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>, &mut Vec<serde_json::Value>)) {
    let path = pins_path();
    let mut v: serde_json::Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({ "pinned_apps": {}, "pinned_order": [] }));
    let mut apps = v["pinned_apps"].as_object().cloned().unwrap_or_default();
    let mut order = v["pinned_order"].as_array().cloned().unwrap_or_default();
    f(&mut apps, &mut order);
    v["pinned_apps"] = serde_json::Value::Object(apps);
    v["pinned_order"] = serde_json::Value::Array(order);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(s) = serde_json::to_string_pretty(&v) {
        let _ = std::fs::write(&path, s);
    }
    STALE.with(|s| s.set(true));
}

/// Pins an app at the end of the pins.
pub fn pin(app: &App) {
    let (id, title) = (app.id.clone(), app.name.clone());
    edit_pins(|apps, order| {
        apps.insert(id.clone(), serde_json::json!({ "title": title }));
        if !order.iter().any(|x| x.as_str() == Some(&id)) {
            order.push(serde_json::Value::String(id));
        }
    });
}

pub fn unpin(id: &str) {
    edit_pins(|apps, order| {
        apps.remove(id);
        order.retain(|x| x.as_str() != Some(id));
    });
}

/// Starts a program or document with arguments.
pub fn open(file: &str, args: &str) {
    unsafe {
        let (f, a, v) = (wide(file), wide(args), wide("open"));
        ShellExecuteW(None, PCWSTR(v.as_ptr()), PCWSTR(f.as_ptr()), if args.is_empty() { PCWSTR::null() } else { PCWSTR(a.as_ptr()) }, PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// The program an app runs: its first window's, else its path id's, else its shortcut's target.
pub fn program_path(app: &App) -> String {
    app.windows
        .first()
        .map(|w| w.exe.clone())
        .or_else(|| app.id.strip_prefix("path:").map(|p| p.split('|').next().unwrap_or("").to_string()))
        .or_else(|| app.shortcut.as_deref().and_then(shortcut_target))
        .unwrap_or_default()
}

#[derive(Clone, Debug)]
pub enum JumpKind {
    Window,
    Private,
    Profile,
    Folder,
    RecycleBin { items: i64, bytes: i64 },
}

#[derive(Clone, Debug)]
pub struct JumpItem {
    pub kind: JumpKind,
    pub text: String,
    pub target: String,
    pub arguments: String,
}

/// The recycle bin's (items, bytes).
pub fn recycle_bin() -> (i64, i64) {
    unsafe {
        let mut info = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        let _ = SHQueryRecycleBinW(PCWSTR::null(), &mut info);
        (info.i64NumItems, info.i64Size)
    }
}

pub fn empty_recycle_bin() {
    unsafe {
        let _ = SHEmptyRecycleBinW(None, PCWSTR::null(), 0);
    }
    STALE.with(|s| s.set(true));
}

/// Quick Access's pinned folders: (name, path).
fn quick_access() -> Vec<(String, String)> {
    unsafe {
        (|| -> Option<Vec<(String, String)>> {
            let w = wide("shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}");
            let home: IShellItem = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).ok()?;
            let items: IEnumShellItems = home.BindToHandler(None, &BHID_EnumItems).ok()?;
            let mut out = Vec::new();
            loop {
                let mut got = [None];
                let mut n = 0;
                if items.Next(&mut got, Some(&mut n)).is_err() || n == 0 {
                    break;
                }
                let Some(item) = got[0].take() else { break };
                let attrs = item.GetAttributes(SFGAO_FOLDER | SFGAO_FILESYSTEM).unwrap_or_default();
                if attrs.0 & (SFGAO_FOLDER.0 | SFGAO_FILESYSTEM.0) != (SFGAO_FOLDER.0 | SFGAO_FILESYSTEM.0) {
                    continue;
                }
                let (Ok(name), Ok(path)) = (item.GetDisplayName(SIGDN_NORMALDISPLAY), item.GetDisplayName(SIGDN_FILESYSPATH)) else { continue };
                out.push((name.to_string().unwrap_or_default(), path.to_string().unwrap_or_default()));
                CoTaskMemFree(Some(name.0 as *const _));
                CoTaskMemFree(Some(path.0 as *const _));
            }
            Some(out)
        })()
        .unwrap_or_default()
    }
}

/// Windows Terminal's visible profiles.
fn terminal_profiles() -> Vec<String> {
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Packages");
    for pkg in ["Microsoft.WindowsTerminal_8wekyb3d8bbwe", "Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe"] {
        let Ok(text) = std::fs::read_to_string(base.join(pkg).join(r"LocalState\settings.json")) else { continue };
        // the file allows comments
        let clean: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&clean) else { continue };
        let list = v["profiles"]["list"].as_array().or(v["profiles"].as_array()).cloned().unwrap_or_default();
        return list
            .iter()
            .filter(|p| !p["hidden"].as_bool().unwrap_or(false))
            .filter_map(|p| p["name"].as_str().map(str::to_string))
            .collect();
    }
    Vec::new()
}

/// YASB's jumpList: a few things each known app can start.
pub fn jump_list(app: &App) -> Vec<JumpItem> {
    let program = program_path(app);
    let exe = program.rsplit('\\').next().unwrap_or("").to_lowercase();
    let item = |kind, text: &str, target: &str, args: &str| JumpItem { kind, text: text.into(), target: target.into(), arguments: args.into() };
    match exe.as_str() {
        "msedge.exe" => vec![item(JumpKind::Window, "New window", &program, "--new-window"), item(JumpKind::Private, "New InPrivate window", &program, "--inprivate")],
        "chrome.exe" | "brave.exe" | "vivaldi.exe" => {
            vec![item(JumpKind::Window, "New window", &program, "--new-window"), item(JumpKind::Private, "New Incognito window", &program, "--incognito")]
        }
        "firefox.exe" | "zen.exe" => vec![item(JumpKind::Window, "New window", &program, "-new-window"), item(JumpKind::Private, "New private window", &program, "-private-window")],
        "code.exe" | "code - insiders.exe" => vec![item(JumpKind::Window, "New window", &program, "--new-window")],
        "windowsterminal.exe" => terminal_profiles().iter().map(|p| item(JumpKind::Profile, p, "wt.exe", &format!("-p \"{p}\""))).collect(),
        "explorer.exe" => {
            let mut v: Vec<JumpItem> = quick_access().iter().map(|(n, p)| item(JumpKind::Folder, n, "explorer.exe", &format!("\"{p}\""))).collect();
            let (items, bytes) = recycle_bin();
            v.push(JumpItem { kind: JumpKind::RecycleBin { items, bytes }, text: "Recycle Bin".into(), target: String::new(), arguments: String::new() });
            v
        }
        _ => Vec::new(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub path: String,
    pub memory: u64,
    pub count: usize,
    pub started: String,
}

/// Memory, process count, path and start time of every process of a program (what YASB asks PowerShell for).
pub fn stats(program: &str) -> Stats {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::ProcessStatus::*;
    use windows::Win32::System::Threading::*;
    let want = program.rsplit('\\').next().unwrap_or(program).to_lowercase();
    let want = if want.ends_with(".exe") { want } else { format!("{want}.exe") };
    let mut s = Stats::default();
    let mut earliest: Option<FILETIME> = None;
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return s };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            if String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase() == want {
                s.count += 1;
                if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, e.th32ProcessID) {
                    let mut mem = PROCESS_MEMORY_COUNTERS::default();
                    if GetProcessMemoryInfo(p, &mut mem, std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32).is_ok() {
                        s.memory += mem.WorkingSetSize as u64;
                    }
                    if s.path.is_empty() {
                        let mut buf = [0u16; 1024];
                        let mut len = buf.len() as u32;
                        if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok() {
                            s.path = String::from_utf16_lossy(&buf[..len as usize]);
                        }
                    }
                    let (mut c, mut x, mut k, mut u) = Default::default();
                    if GetProcessTimes(p, &mut c, &mut x, &mut k, &mut u).is_ok() {
                        let v = |f: &FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
                        if earliest.map_or(true, |e| v(&c) < v(&e)) {
                            earliest = Some(c);
                        }
                    }
                    let _ = CloseHandle(p);
                }
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        if let Some(ft) = earliest {
            s.started = short_date_time(&ft);
        }
    }
    s
}

/// A FILETIME as .NET's "g": the culture's short date and short time.
unsafe fn short_date_time(ft: &FILETIME) -> String {
    use windows::Win32::Globalization::*;
    use windows::Win32::System::Time::*;
    let mut local = FILETIME::default();
    let mut st = SYSTEMTIME::default();
    let mut utc = SYSTEMTIME::default();
    if FileTimeToSystemTime(ft, &mut utc).is_err() || SystemTimeToTzSpecificLocalTime(None, &utc, &mut st).is_err() {
        return String::new();
    }
    let _ = &mut local;
    let mut d = [0u16; 64];
    let mut t = [0u16; 64];
    let dn = GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, Some(&st), PCWSTR::null(), Some(&mut d), PCWSTR::null());
    let tn = GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&st), PCWSTR::null(), Some(&mut t));
    let s = |b: &[u16], n: i32| String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]);
    format!("{} {}", s(&d, dn), s(&t, tn))
}

/// An AUMID's name as Start shows it, cached.
pub fn aumid_name(aumid: &str) -> Option<String> {
    thread_local! {
        static NAMES: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
    }
    if let Some(n) = NAMES.with(|m| m.borrow().get(aumid).cloned()) {
        return n;
    }
    let n = unsafe {
        (|| -> Option<String> {
            let w = wide(&format!("shell:AppsFolder\\{aumid}"));
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).ok()?;
            let s = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
            let out = s.to_string().ok();
            CoTaskMemFree(Some(s.0 as *const _));
            out.filter(|s| !s.is_empty() && !s.contains('!'))
        })()
    };
    NAMES.with(|m| m.borrow_mut().insert(aumid.to_string(), n.clone()));
    n
}

/// The id of the app a window belongs to.
pub fn window_app_id(hwnd: isize) -> String {
    unsafe {
        let exe = crate::win::window_exe(hwnd).unwrap_or_default();
        app_id(HWND(hwnd as *mut _), &exe)
    }
}
