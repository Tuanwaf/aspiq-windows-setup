// aspiq-bar: the yasbelestia YASB frame, redrawn natively with Direct2D so it can replace YASB.
//
//   aspiq-bar.exe                          preview window: the whole screen scaled down, live, pointer works
//   aspiq-bar.exe --outlines               preview with the window rectangles outlined
//   aspiq-bar.exe --shot out.png [--input "move 24,500; wait 400"]
//                                          render the screen to a PNG, after replaying pointer input
//   aspiq-bar.exe --live [--force]         the real thing: docked windows on the screen edges. Refuses to start while
//                                          YASB runs (they'd fight over the edges) unless --force.
//
// specs/*.md describe each YASB widget being ported.

#![windows_subsystem = "windows"]
// widgets are being ported: helpers land before their users
#![allow(dead_code)]

mod anim;
mod apps;
mod audio;
mod bluetooth;
mod brightness;
mod gfx;
mod host;
mod hotkeys;
mod dates;
mod drawer;
mod foreground;
mod komorebi;
mod network;
mod levels;
mod media;
mod notes;
mod online;
mod perf;
mod notifications;
mod panel;
mod pomodoro;
mod popout;
mod scene;
mod search;
mod system;
mod theme;
mod toasts;
mod tooltip;
mod tray;
mod updates;
mod user;
mod wallpapers;
mod widgets;
mod wifi;
mod win;

use std::os::windows::process::CommandExt;

use windows::core::Result;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

use gfx::Rect;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// HKCU\Control Panel\Desktop\WallPaper
fn wallpaper_path() -> Option<String> {
    let out = std::process::Command::new("reg")
        .args(["query", r"HKCU\Control Panel\Desktop", "/v", "WallPaper"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let line = text.lines().find(|l| l.contains("REG_SZ"))?;
    let p = line.split("REG_SZ").nth(1)?.trim().to_string();
    std::path::Path::new(&p).exists().then_some(p)
}

fn primary_screen() -> Rect {
    unsafe {
        let m = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut mi).as_bool() {
            let r = mi.rcMonitor;
            return Rect::new(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
        }
        Rect::new(0.0, 0.0, 1920.0, 1080.0)
    }
}

fn yasb_running() -> bool {
    std::process::Command::new("tasklist")
        .args(["/fi", "imagename eq yasb.exe", "/nh"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains("yasb.exe"))
        .unwrap_or(false)
}

fn main() -> Result<()> {
    let r = run();
    if let Err(e) = &r {
        eprintln!("{e:?}");
    }
    // skip thread-local destructors: cached Direct2D objects must not be released after their factory
    std::process::exit(if r.is_ok() { 0 } else { 1 });
}

fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let args: Vec<String> = std::env::args().skip(1).collect();
        let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned());
        let flag = |name: &str| args.iter().any(|a| a == name);

        let g = gfx::Gfx::new()?;
        let mut scene = scene::Scene::new(g, primary_screen(), theme::load());

        if flag("--probe") {
            // prints what the status services read (changes nothing)
            eprintln!("output {:?}", audio::output());
            eprintln!("input {:?}", audio::input());
            eprintln!("apps {:?}", audio::refresh_apps());
            bluetooth::watch(true);
            let _ = network::get();
            std::thread::sleep(std::time::Duration::from_secs(4));
            eprintln!("net {:?}", network::get());
            eprintln!("bt present {} {:?}", bluetooth::present(), bluetooth::get());
            eprintln!("battery {:?}", bluetooth::battery());
            notifications::refresh();
            std::thread::sleep(std::time::Duration::from_secs(3));
            let c = notifications::get();
            eprintln!("notes allowed {} count {} dnd {}", c.allowed, c.notes.len(), notifications::dnd());
            for n in c.notes.iter().take(4) { eprintln!("  {} | {} | {} | logo {:?} hero {:?} img {:?} act {:?}", n.app_name, n.title, n.attribution, n.logo, n.hero, n.image, n.activation); }
            return Ok(());
        }
        // the tray: always live; elsewhere only when asked (it broadcasts TaskbarCreated so apps re-add their icons)
        // (--live starts it itself, after docking: app bar requests go to the first Shell_TrayWnd, and when that is
        // ours, Explorer accepts the forwarded registration but never takes the space off the work area)
        if flag("--tray") && !flag("--live") {
            let wait = if flag("--shot") { 500 } else { 5000 };
            tray::start(scene.w.g.wic.clone(), Some(std::time::Duration::from_millis(wait)));
        }
        if flag("--shot") {
            let out = arg("--shot").unwrap_or_else(|| "aspiq-bar.png".into());
            scene.wallpaper = wallpaper_path();
            // one komorebi state, no subscription
            if let Some(s) = komorebi::query() {
                *scene.w.komorebi.lock().unwrap() = s;
            }
            foreground::refresh();
            return host::shot(&mut scene, &out, &arg("--input").unwrap_or_default());
        }

        komorebi::follow(scene.w.komorebi.clone(), host::notify);
        foreground::follow();
        if flag("--bench") {
            return host::bench(scene, &arg("--input").unwrap_or_default());
        }
        if flag("--live") {
            // Reload: the old copy must let go of the screen edges and hotkeys first
            if let Some(pid) = arg("--after").and_then(|p| p.parse::<u32>().ok()) {
                use windows::Win32::System::Threading::*;
                if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                    WaitForSingleObject(h, 8000);
                    let _ = windows::Win32::Foundation::CloseHandle(h);
                }
            }
            if yasb_running() && !flag("--force") {
                return Ok(());
            }
            // one live bar at a time
            let _one = windows::Win32::System::Threading::CreateMutexW(None, true, windows::core::w!("Local\\AspiqBarLive"));
            if windows::Win32::Foundation::GetLastError() == windows::Win32::Foundation::ERROR_ALREADY_EXISTS {
                return Ok(());
            }
            // started again: not "closed on purpose" any more (aspiq-desktop restarts a bar that is gone without it)
            let _ = std::fs::remove_file(exited_marker());
            wallpapers::watch();
            host::live(scene)?;
        } else {
            scene.wallpaper = wallpaper_path();
            host::preview(scene, flag("--outlines"))?;
        }
        komorebi::unsubscribe();
        Ok(())
    }
}

/// Written when the bar is closed from its menu, so aspiq-desktop doesn't start it again.
pub fn exited_marker() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"AspiqBar\exited-by-user")
}
