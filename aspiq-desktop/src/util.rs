// Small helpers: wide strings, the log, processes, waiting.

use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE};

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn env_path(var: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).unwrap_or_default())
}

pub fn local_app_data() -> PathBuf {
    env_path("LOCALAPPDATA")
}

pub fn user_profile() -> PathBuf {
    env_path("USERPROFILE")
}

pub fn windows_dir() -> PathBuf {
    let w = env_path("SystemRoot");
    if w.as_os_str().is_empty() { PathBuf::from(r"C:\Windows") } else { w }
}

// ---- log ----

static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn log_dir() -> PathBuf {
    local_app_data().join("AspiqDesktop")
}

pub fn log_path() -> PathBuf {
    log_dir().join("aspiq-desktop.log")
}

pub fn now_string() -> String {
    unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
}

pub fn log(msg: impl AsRef<str>) {
    let _g = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = fs::create_dir_all(log_dir());
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path()) {
        let _ = writeln!(f, "{}  {}", now_string(), msg.as_ref());
    }
}

/// Keeps the log under 256 KB: drops all but the last 500 lines.
pub fn trim_log() {
    let p = log_path();
    if let Ok(m) = fs::metadata(&p) {
        if m.len() > 256 * 1024 {
            if let Ok(text) = fs::read_to_string(&p) {
                let lines: Vec<&str> = text.lines().collect();
                let keep = &lines[lines.len().saturating_sub(500)..];
                let _ = fs::write(&p, keep.join("\n") + "\n");
            }
        }
    }
}

// ---- processes ----

/// Process ids whose exe name (without .exe, any case) is `name`.
pub fn pids_of(name: &str) -> Vec<u32> {
    let want = format!("{}.exe", name.to_ascii_lowercase());
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e);
        while ok != 0 {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let exe = String::from_utf16_lossy(&e.szExeFile[..len]).to_ascii_lowercase();
            if exe == want {
                out.push(e.th32ProcessID);
            }
            ok = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    out
}

pub fn process_name(pid: u32) -> String {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return String::new();
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e);
        let mut name = String::new();
        while ok != 0 {
            if e.th32ProcessID == pid {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                name = String::from_utf16_lossy(&e.szExeFile[..len]);
                break;
            }
            ok = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
        name.trim_end_matches(".exe").to_string()
    }
}

pub fn is_running(name: &str) -> bool {
    !pids_of(name).is_empty()
}

/// Ends every process called `name`; returns what could not be ended.
pub fn kill_all(name: &str) -> Vec<String> {
    let mut errors = Vec::new();
    for pid in pids_of(name) {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
            if h.is_null() {
                errors.push(format!("could not open {} {}", name, pid));
                continue;
            }
            if TerminateProcess(h, 1) == 0 {
                errors.push(format!("could not end {} {}", name, pid));
            } else {
                WaitForSingleObject(h, 5000);
            }
            CloseHandle(h);
        }
    }
    errors
}

/// Runs a program hidden and waits; its exit code, or -1 if it timed out or could not start.
/// Output goes nowhere, so a large `komorebic state` can't block on a full pipe.
pub fn run(file: &str, args: &[&str], timeout_ms: u64) -> i32 {
    let child = Command::new(file)
        .args(args)
        .current_dir(user_profile())
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(_) => return -1,
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code().unwrap_or(-1),
            Ok(None) => {}
            Err(_) => return -1,
        }
        if start.elapsed() >= Duration::from_millis(timeout_ms) {
            let _ = child.kill();
            let _ = child.wait();
            return -1;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Starts a long-running program with no console window and doesn't wait for it.
/// `raw` is passed to the command line as it is (for cmd's quoting).
pub fn launch(file: &str, raw: &str) -> bool {
    let mut c = Command::new(file);
    c.current_dir(user_profile()).creation_flags(CREATE_NO_WINDOW);
    if !raw.is_empty() {
        c.raw_arg(raw);
    }
    match c.spawn() {
        Ok(_) => true,
        Err(e) => {
            log(format!("could not start {}: {}", file, e));
            false
        }
    }
}

pub fn wait_for(timeout_ms: u64, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(timeout_ms) {
        if cond() {
            return true;
        }
        thread::sleep(Duration::from_millis(300));
    }
    cond()
}

pub fn sleep_ms(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

// ---- files ----

pub fn file_len(p: &PathBuf) -> u64 {
    fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

/// Text appended to a file after `offset` (YASB keeps its log open; std opens with full sharing).
pub fn text_since(p: &PathBuf, offset: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = match fs::File::open(p) {
        Ok(f) => f,
        Err(_) => return String::new(),
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let from = if len < offset { 0 } else { offset }; // rotated
    if f.seek(SeekFrom::Start(from)).is_err() {
        return String::new();
    }
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}
