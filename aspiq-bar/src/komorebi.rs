// komorebi's state, kept current through its subscriber pipe (as YASB does): we create a named pipe, ask komorebi
// to write to it (`komorebic subscribe-pipe`), and read one JSON line per event, each with the full state.
// The reader never blocks on anything else, because komorebi waits on a subscriber that stops reading (that is how
// a hung YASB froze it).

use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{ReadFile, PIPE_ACCESS_INBOUND};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_WAIT,
};

const KOMOREBIC: &str = r"C:\Program Files\komorebi\bin\komorebic.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Default, Debug)]
pub struct Workspace {
    pub name: String,
    pub windows: usize,
    /// Its windows: containers' windows in order, then monocle, maximised and floating (unique)
    pub hwnds: Vec<isize>,
    /// layout.Default, e.g. "BSP"
    pub layout: String,
    pub monocle: bool,
    pub tile: bool,
}

#[derive(Clone, Default, Debug)]
pub struct State {
    pub connected: bool,
    pub paused: bool,
    pub workspaces: Vec<Workspace>,
    pub focused: usize,
    /// Index of the monitor these workspaces belong to (for focus-monitor-workspace)
    pub monitor: usize,
    pub title: String,
    pub exe: String,
    pub layout: String,
}

fn count(v: &serde_json::Value) -> usize {
    // Rings are {"elements": [...], "focused": n}; older versions used plain arrays
    if let Some(a) = v.get("elements").and_then(|e| e.as_array()) {
        a.len()
    } else {
        v.as_array().map(|a| a.len()).unwrap_or(0)
    }
}

pub fn parse(state: &serde_json::Value) -> Option<State> {
    let monitors = state.get("monitors")?;
    let mi = monitors.get("focused").and_then(|f| f.as_u64()).unwrap_or(0) as usize;
    let mon = monitors.get("elements")?.get(mi)?;
    let wss = mon.get("workspaces")?;
    let focused = wss.get("focused").and_then(|f| f.as_u64()).unwrap_or(0) as usize;
    let paused = state.get("is_paused").and_then(|p| p.as_bool()).unwrap_or(false);
    let mut out = State { connected: true, paused, focused, monitor: mi, ..Default::default() };
    for (i, ws) in wss.get("elements")?.as_array()?.iter().enumerate() {
        let name = ws.get("name").and_then(|n| n.as_str()).map(str::to_string).unwrap_or_else(|| (i + 1).to_string());
        let mut windows = 0;
        if let Some(cs) = ws.get("containers").and_then(|c| c.get("elements")).and_then(|e| e.as_array()) {
            for c in cs {
                windows += count(c.get("windows").unwrap_or(&serde_json::Value::Null)).max(1);
            }
        }
        windows += count(ws.get("floating_windows").unwrap_or(&serde_json::Value::Null));
        if ws.get("monocle_container").map(|m| !m.is_null()).unwrap_or(false) {
            windows += 1;
        }
        if ws.get("maximized_window").map(|m| !m.is_null()).unwrap_or(false) {
            windows += 1;
        }
        if i == focused {
            out.layout = ws
                .get("layout")
                .and_then(|l| l.get("Default").and_then(|d| d.as_str()).or(l.as_str()))
                .unwrap_or("")
                .to_string();
            // the focused window of the focused container
            if let Some(cs) = ws.get("containers") {
                let ci = cs.get("focused").and_then(|f| f.as_u64()).unwrap_or(0) as usize;
                if let Some(ws_) = cs.get("elements").and_then(|e| e.get(ci)).and_then(|c| c.get("windows")) {
                    let wi = ws_.get("focused").and_then(|f| f.as_u64()).unwrap_or(0) as usize;
                    if let Some(w) = ws_.get("elements").and_then(|e| e.get(wi)) {
                        out.title = w.get("title").and_then(|t| t.as_str()).unwrap_or("").to_string();
                        out.exe = w.get("exe").and_then(|t| t.as_str()).unwrap_or("").to_string();
                    }
                }
            }
        }
        let mut hwnds: Vec<isize> = Vec::new();
        let mut take = |w: &serde_json::Value| {
            if let Some(h) = w.get("hwnd").and_then(|h| h.as_i64()) {
                if !hwnds.contains(&(h as isize)) {
                    hwnds.push(h as isize);
                }
            }
        };
        let mut take_container = |c: &serde_json::Value| {
            if let Some(ws_) = c.get("windows").and_then(|w| w.get("elements").or(Some(w))).and_then(|e| e.as_array()) {
                ws_.iter().for_each(&mut take);
            }
        };
        if let Some(cs) = ws.get("containers").and_then(|c| c.get("elements")).and_then(|e| e.as_array()) {
            cs.iter().for_each(&mut take_container);
        }
        if let Some(m) = ws.get("monocle_container").filter(|m| !m.is_null()) {
            take_container(m);
        }
        drop(take_container);
        if let Some(m) = ws.get("maximized_window").filter(|m| !m.is_null()) {
            take(m);
        }
        if let Some(fl) = ws.get("floating_windows").and_then(|w| w.get("elements").or(Some(w))).and_then(|e| e.as_array()) {
            fl.iter().for_each(&mut take);
        }
        let layout = ws
            .get("layout")
            .and_then(|l| l.get("Default").and_then(|d| d.as_str()).or(l.as_str()).or(l.get("Custom").map(|_| "Custom")))
            .unwrap_or("BSP")
            .to_string();
        let monocle = ws.get("monocle_container").is_some_and(|m| !m.is_null());
        let tile = ws.get("tile").and_then(|t| t.as_bool()).unwrap_or(true);
        out.workspaces.push(Workspace { name, windows: hwnds.len().max(if windows > 0 { 1 } else { 0 }), hwnds, layout, monocle, tile });
    }
    Some(out)
}

fn komorebic(args: &[&str]) -> Option<String> {
    let out = Command::new(KOMOREBIC)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Runs a komorebic command without waiting (hidden).
pub fn command(args: &[&str]) {
    let _ = Command::new(KOMOREBIC).args(args).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

pub fn pipe_name() -> String {
    format!("aspiq-bar-{}", std::process::id())
}

pub fn unsubscribe() {
    let _ = komorebic(&["unsubscribe-pipe", &pipe_name()]);
}

/// Keeps `shared` current; calls `changed` after each update. Never returns.
pub fn follow(shared: Arc<Mutex<State>>, changed: impl Fn() + Send + 'static) {
    thread::spawn(move || loop {
        // The current state first: the pipe only speaks when something changes
        if let Some(text) = komorebic(&["state"]) {
            if let Some(s) = serde_json::from_str(&text).ok().as_ref().and_then(parse) {
                *shared.lock().unwrap() = s;
                changed();
            }
        }
        let name = pipe_name();
        let full = HSTRING::from(format!(r"\\.\pipe\{}", name));
        let pipe: HANDLE = unsafe {
            CreateNamedPipeW(
                &full,
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                0,
                1 << 20,
                0,
                None,
            )
        };
        if pipe.is_invalid() {
            thread::sleep(Duration::from_secs(3));
            continue;
        }
        // komorebic returns once komorebi has been told; komorebi then connects to the pipe
        let asked = komorebic(&["subscribe-pipe", &name]).is_some();
        let connected = asked
            && unsafe {
                match ConnectNamedPipe(pipe, None) {
                    Ok(()) => true,
                    Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
                }
            };
        if connected {
            let mut pending: Vec<u8> = Vec::new();
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let mut read = 0u32;
                let ok = unsafe { ReadFile(pipe, Some(&mut buf), Some(&mut read), None) };
                if ok.is_err() || read == 0 {
                    break; // komorebi stopped or restarted
                }
                pending.extend_from_slice(&buf[..read as usize]);
                while let Some(nl) = pending.iter().position(|&b| b == b'\n') {
                    let line: Vec<u8> = pending.drain(..=nl).collect();
                    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&line) {
                        if let Some(s) = v.get("state").and_then(parse) {
                            *shared.lock().unwrap() = s;
                            changed();
                        }
                    }
                }
            }
        }
        unsafe {
            let _ = DisconnectNamedPipe(pipe);
            let _ = CloseHandle(pipe);
        }
        shared.lock().unwrap().connected = false;
        changed();
        thread::sleep(Duration::from_secs(2));
    });
}

/// komorebi's state once, without subscribing.
pub fn query() -> Option<State> {
    let out = Command::new(KOMOREBIC).arg("state").creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).output().ok()?;
    serde_json::from_slice(&out.stdout).ok().as_ref().and_then(parse)
}
