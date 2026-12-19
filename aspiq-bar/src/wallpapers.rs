// Wallpapers (specs/FrameWallpapers.md 5, FrameWallpaperSync.md 5): the Wallpaper Engine (or picture folder) list,
// setting one, and keeping the theme in the wallpaper's colours (matugen/apply.ps1 whenever Windows' WallPaper value
// changes; the theme file it writes is reloaded by the scene).

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const ENGINE: &str = "C:/Program Files (x86)/Steam/steamapps/common/wallpaper_engine";
const PLAYLIST: &str = "YASB";

#[derive(Clone, Debug)]
pub struct Item {
    pub title: String,
    pub preview: String,
    pub project: String,
    pub folder: String,
}

#[derive(Clone, Debug, Default)]
pub struct List {
    pub engine: bool,
    pub items: Vec<Item>,
    /// the folder (engine) or file (folders) shown on monitor 0
    pub current: String,
}

static LIST: Mutex<(List, bool)> = Mutex::new((List { engine: false, items: Vec::new(), current: String::new() }, false));

fn slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn engine_list() -> (Vec<Item>, String) {
    let engine = PathBuf::from(ENGINE);
    let workshop = engine.parent().and_then(|p| p.parent()).map(|p| p.join(r"workshop\content\431960")).unwrap_or_default();
    let roots = [workshop, engine.join(r"projects\myprojects"), engine.join(r"projects\defaultprojects")];
    let config = std::fs::read_to_string(engine.join("config.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok());
    let mut only: Option<Vec<String>> = None;
    let mut current = String::new();
    if let Some(serde_json::Value::Object(users)) = &config {
        for (_, u) in users {
            if let Some(lists) = u["general"]["playlists"].as_array() {
                if let Some(l) = lists.iter().find(|l| l["name"] == PLAYLIST) {
                    only = Some(
                        l["items"].as_array().map(|a| a.iter().filter_map(|i| i.as_str()).map(|p| slash(Path::new(p).parent().unwrap_or(Path::new("")))).collect()).unwrap_or_default(),
                    );
                }
            }
            if let Some(f) = u["general"]["wallpaperconfig"]["selectedwallpapers"]["Monitor0"]["file"].as_str() {
                current = slash(Path::new(f).parent().unwrap_or(Path::new("")));
            }
        }
    }
    let mut items = Vec::new();
    for root in roots {
        let Ok(rd) = std::fs::read_dir(&root) else { continue };
        for e in rd.flatten() {
            let dir = e.path();
            if !dir.is_dir() {
                continue;
            }
            let folder = slash(&dir);
            if only.as_ref().is_some_and(|o| !o.iter().any(|f| f.eq_ignore_ascii_case(&folder))) {
                continue;
            }
            let pj = dir.join("project.json");
            let Some(p) = std::fs::read_to_string(&pj).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok()) else { continue };
            let Some(prev) = p["preview"].as_str() else { continue };
            let preview = dir.join(prev);
            if !preview.exists() {
                continue;
            }
            let title = p["title"].as_str().filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| e.file_name().to_string_lossy().into_owned());
            items.push(Item { title, preview: slash(&preview), project: slash(&pj), folder });
        }
    }
    items.sort_by_key(|i| i.title.to_lowercase());
    (items, current)
}

fn folder_list() -> (Vec<Item>, String) {
    let folder = crate::widgets::settings::string("wallpaperFolder").filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Pictures")
    });
    let mut items: Vec<Item> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| ["jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff", "webp"].contains(&x.to_string_lossy().to_lowercase().as_str())))
        .map(|p| {
            let s = p.to_string_lossy().into_owned();
            Item { title: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), preview: s.clone(), project: String::new(), folder: s }
        })
        .collect();
    items.sort_by_key(|i| i.title.to_lowercase());
    (items, desktop_wallpaper().unwrap_or_default())
}

fn desktop_wallpaper() -> Option<String> {
    use windows::Win32::System::Registry::*;
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, windows::core::w!("Control Panel\\Desktop"), windows::core::w!("WallPaper"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut len)).ok().ok()?;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buf[..n]))
}

/// Lists again in the background (on open); `get()` keeps the previous list until it's done.
pub fn refresh() {
    {
        let mut l = LIST.lock().unwrap();
        if l.1 {
            return;
        }
        l.1 = true;
    }
    std::thread::spawn(|| {
        let source = crate::widgets::settings::string("wallpaperSource").unwrap_or_else(|| "auto".into());
        let (mut items, mut current, mut engine) = (Vec::new(), String::new(), false);
        if source != "folders" {
            (items, current) = engine_list();
            engine = source == "wallpaperengine" || !items.is_empty();
        }
        if !engine {
            (items, current) = folder_list();
        }
        *LIST.lock().unwrap() = (List { engine, items, current }, false);
        crate::host::notify();
    });
}

pub fn get() -> List {
    LIST.lock().unwrap().0.clone()
}

/// Sets a wallpaper (None = a random one) on monitor 0 and recolours from its picture.
pub fn pick(index: Option<usize>) {
    let l = get();
    if l.items.is_empty() {
        return;
    }
    let i = index.unwrap_or_else(|| (crate::pomodoro::now_ms() as usize).wrapping_mul(2654435761) % l.items.len()).min(l.items.len() - 1);
    let item = l.items[i].clone();
    if l.engine {
        let _ = std::process::Command::new(Path::new(ENGINE).join("wallpaper64.exe"))
            .args(["-control", "openWallpaper", "-file", &item.project, "-monitor", "0"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        recolour(Some(item.preview.clone()));
        LIST.lock().unwrap().0.current = item.folder;
    } else {
        unsafe {
            use windows::Win32::System::Com::*;
            use windows::Win32::UI::Shell::*;
            if let Ok(dw) = CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL) {
                let _ = dw.SetWallpaper(windows::core::PCWSTR::null(), &windows::core::HSTRING::from(item.preview.as_str()));
            }
        }
        LIST.lock().unwrap().0.current = item.folder;
    }
    crate::host::notify();
}

// ---------------------------------------------------------------- the theme follows the wallpaper

static RECOLOUR: Mutex<(bool, Option<Option<String>>)> = Mutex::new((false, None));

/// Runs matugen/apply.ps1 (from `image`, else Windows' wallpaper); one at a time, the latest request runs last.
pub fn recolour(image: Option<String>) {
    {
        let mut r = RECOLOUR.lock().unwrap();
        if r.0 {
            r.1 = Some(image);
            return;
        }
        r.0 = true;
    }
    std::thread::spawn(move || {
        let mut next = Some(image);
        while let Some(img) = next.take() {
            let s = crate::system::settings();
            let script = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(r".config\yasb\matugen\apply.ps1");
            let mut cmd = std::process::Command::new("powershell.exe");
            cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]).arg(&script);
            if let Some(i) = &img {
                cmd.args(["-Image", i]);
            }
            cmd.args(["-Scheme", s["scheme"].as_str().unwrap_or("scheme-smart"), "-Mode", s["schemeMode"].as_str().unwrap_or("dark")]);
            match cmd.creation_flags(CREATE_NO_WINDOW).output() {
                Ok(o) if !o.status.success() => eprintln!("matugen failed: {}", String::from_utf8_lossy(&o.stderr).trim()),
                Err(e) => eprintln!("matugen failed: {e}"),
                _ => {}
            }
            crate::host::notify();
            let mut r = RECOLOUR.lock().unwrap();
            next = r.1.take();
            if next.is_none() {
                r.0 = false;
            }
        }
    });
}

/// Watches Windows' WallPaper value and recolours on every change (and once at start). Only in the live bar.
pub fn watch() {
    std::thread::spawn(|| unsafe {
        use windows::Win32::System::Registry::*;
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, windows::core::w!("Control Panel\\Desktop"), 0, KEY_NOTIFY | KEY_QUERY_VALUE, &mut key).is_err() {
            eprintln!("The wallpaper watch stopped");
            return;
        }
        let mut last = String::new();
        loop {
            let now = desktop_wallpaper().unwrap_or_default();
            if !now.trim().is_empty() && now != last {
                last = now;
                // a short settle: Wallpaper Engine writes its snapshot then the value
                std::thread::sleep(std::time::Duration::from_millis(300));
                recolour(None);
            }
            if RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, None, false).is_err() {
                std::thread::sleep(std::time::Duration::from_secs(5));
            }
        }
    });
}

/// Modified time of the generated theme file, to reload the colours when it changes.
pub fn theme_stamp() -> Option<std::time::SystemTime> {
    let p = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(r".config\yasb\themes\matugen.qml");
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}
