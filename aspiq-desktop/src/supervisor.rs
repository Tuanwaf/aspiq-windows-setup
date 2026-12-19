// Starts komorebi, whkd and YASB at logon and keeps them healthy. A port of KomorebiWatchdog.cs, with everything
// learned on 2026-12-19:
// - komorebi needs focus permission at launch (see fg.rs); launched by us (Explorer started us), not Task Scheduler.
// - whkd only once komorebi runs. aspiq-bar doesn't wait for komorebi (it reconnects on its own), only for Explorer's
//   taskbar; keep us in the HKCU Run key (no logon task) and Explorer's Serialize startup delay at 0 for a fast start.
// - YASB only once komorebi answers, through Explorer (a YASB started as our own child hangs), and its first launch
//   after login often hangs after "Virtual desktop COM ready": check yasb.log for its bars, relaunch if missing.
// - A hung YASB freezes komorebi (it holds its window manager lock writing to YASB's pipe): kill only YASB.
// - komorebi not answering 3 checks in a row: run the elevated \Komorebi\Restart task (no UAC prompt).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsHungAppWindow};

use crate::fg;
use crate::util::*;

const KOMOREBI: &str = r"C:\Program Files\komorebi\bin\komorebi.exe";
// not komorebic-no-console.exe: that wrapper always exits 0, hiding failures
const KOMOREBIC: &str = r"C:\Program Files\komorebi\bin\komorebic.exe";
const WHKD: &str = r"C:\Program Files\whkd\bin\whkd.exe";

const INTERVAL_MS: u64 = 10_000; // between checks
const ANSWER_TIMEOUT_MS: u64 = 5_000; // komorebi must answer "state" within this
const FAILURES_TO_RESTART: u32 = 3; // consecutive missed answers before restarting
const STARTUP_GRACE_MS: u64 = 15_000; // after the logon start, before the first check
const RESTART_GRACE_MS: u64 = 60_000; // after a restart, before checking again
const YASB_LOGON_DELAY_MS: u64 = 5_000; // between komorebi answering and starting YASB
const YASB_FAILURES_TO_RESTART: u32 = 2; // consecutive checks with a hung YASB window
const YASB_RESTART_GRACE_MS: u64 = 20_000;
const YASB_BARS_WITHIN_MS: u64 = 8_000; // a good YASB logs "Created on Screen" ~1 s after launch
// YASB hangs when started in roughly the first 1.5-2 min after boot, so keep trying for a while, with growing gaps
const YASB_KEEP_TRYING_MS: u64 = 180_000;
const YASB_GAP_STEP_MS: u64 = 10_000; // gap before try n+1 is n * this, capped below
const YASB_GAP_MAX_MS: u64 = 40_000;

/// Set by --dry-run: check and log, but start, stop and restart nothing.
pub static DRY_RUN: AtomicBool = AtomicBool::new(false);
/// Paused from the tray menu: no automatic restarts.
pub static PAUSED: AtomicBool = AtomicBool::new(false);
/// Held by whatever is starting/stopping things, so the checks and the menu don't run over each other.
pub static OP: Mutex<()> = Mutex::new(());

fn dry() -> bool {
    DRY_RUN.load(Ordering::Relaxed)
}

fn komorebi_log() -> PathBuf {
    local_app_data().join(r"KomorebiControl\komorebi.log")
}

fn yasb_exe() -> PathBuf {
    local_app_data().join(r"Programs\YASB\yasb.exe")
}

fn yasbc_exe() -> PathBuf {
    local_app_data().join(r"Programs\YASB\yasbc.exe")
}

fn yasb_log() -> PathBuf {
    user_profile().join(r".config\yasb\yasb.log")
}

pub fn answers() -> bool {
    run(KOMOREBIC, &["state"], ANSWER_TIMEOUT_MS) == 0
}

// ---- which bar ----
//
// The native Rust bar (aspiq-bar.exe, installed next to us) replaces YASB. bar.txt in the data folder says which one
// runs: "aspiq" (the default when aspiq-bar.exe is installed) or "yasb", switchable from the tray menu.

const ASPIQ_BAR_MS: u64 = 10_000; // a good aspiq-bar has its edges reserved within ~1 s
const ASPIQ_BAR_TRIES: u32 = 5;

pub fn aspiq_bar_exe() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("aspiq-bar.exe"))).unwrap_or_default()
}

fn bar_choice_file() -> PathBuf {
    local_app_data().join(r"AspiqDesktop\bar.txt")
}

/// True when the Rust bar is the bar (else YASB).
pub fn use_aspiq_bar() -> bool {
    let choice = std::fs::read_to_string(bar_choice_file()).unwrap_or_default();
    match choice.trim() {
        "yasb" => false,
        "aspiq" => true,
        _ => aspiq_bar_exe().exists(),
    }
}

pub fn set_bar_choice(aspiq: bool) {
    let _ = std::fs::write(bar_choice_file(), if aspiq { "aspiq" } else { "yasb" });
}

/// The process name of the chosen bar.
fn bar_name() -> &'static str {
    if use_aspiq_bar() { "aspiq-bar" } else { "yasb" }
}

/// Closed from its own menu: leave it closed until asked.
fn aspiq_bar_closed_by_user() -> bool {
    local_app_data().join(r"AspiqBar\exited-by-user").exists()
}

/// Explorer's own taskbar window exists (checked before our bar starts, so its fake Shell_TrayWnd isn't there yet).
fn explorer_tray_ready() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let cls: Vec<u16> = "Shell_TrayWnd".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { !FindWindowW(cls.as_ptr(), std::ptr::null()).is_null() }
}

/// The bars hold the screen edges: the work area is smaller than the screen.
fn edges_reserved() -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SystemParametersInfoW, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA};
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r as *mut RECT as *mut _, 0);
        r.left > 0 || r.top > 0 || r.right < GetSystemMetrics(SM_CXSCREEN) || r.bottom < GetSystemMetrics(SM_CYSCREEN)
    }
}

fn stop_yasb() {
    if !is_running("yasb") {
        return;
    }
    run(&yasbc_exe().to_string_lossy(), &["stop"], 10_000);
    if !wait_for(8000, || !is_running("yasb")) {
        for e in kill_all("yasb") {
            log(e);
        }
    }
    log("yasb stopped (the Rust bar is the bar)");
}

/// Starts the Rust bar (YASB stopped first: the two would fight over the edges) and checks that it reserved the edges;
/// kills and retries when it doesn't.
pub fn start_aspiq_bar() -> bool {
    if dry() {
        log("dry run: would start aspiq-bar");
        return false;
    }
    stop_yasb();
    let exe = aspiq_bar_exe();
    for attempt in 1..=ASPIQ_BAR_TRIES {
        if !is_running("aspiq-bar") {
            launch(&exe.to_string_lossy(), "--live");
        }
        if wait_for(ASPIQ_BAR_MS, || is_running("aspiq-bar") && edges_reserved()) {
            log(format!("aspiq-bar attempt {}: running, edges reserved", attempt));
            return true;
        }
        log(format!("aspiq-bar attempt {}: running {}, edges reserved {}; killing it", attempt, is_running("aspiq-bar"), edges_reserved()));
        for e in kill_all("aspiq-bar") {
            log(e);
        }
        sleep_ms(attempt as u64 * 3000);
    }
    log("aspiq-bar: gave up");
    false
}

pub fn status_line() -> String {
    let on = |n: &str| if is_running(n) { "on" } else { "off" };
    let bar = if use_aspiq_bar() { "bar" } else { "yasb" };
    format!("komorebi {}   whkd {}   {} {}", on("komorebi"), on("whkd"), bar, on(bar_name()))
}

// ---- starting ----

/// Logon start of komorebi, whkd and YASB.
pub fn start_all() {
    let _op = OP.lock().unwrap_or_else(|e| e.into_inner());
    if dry() {
        log(format!("dry run: would start what is not running ({})", status_line()));
        return;
    }
    // The Rust bar first, alongside komorebi: it shows its frame at once and fills the workspaces in when komorebi
    // answers. It only waits for Explorer's taskbar, which app bar registration needs.
    let bar = if use_aspiq_bar() && (!is_running("aspiq-bar") || is_running("yasb")) {
        Some(std::thread::spawn(|| {
            if !wait_for(30_000, explorer_tray_ready) {
                log("Explorer's taskbar not there after 30 s; starting aspiq-bar anyway");
            }
            log("starting aspiq-bar (not waiting for komorebi)");
            start_aspiq_bar();
        }))
    } else {
        None
    };
    if !is_running("komorebi") {
        let klog = komorebi_log();
        if let Some(d) = klog.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::copy(&klog, klog.with_extension("log.old"));
        let _ = std::fs::remove_file(&klog);
        for attempt in 1..=6 {
            if is_running("komorebi") {
                break;
            }
            fg::set_lock_timeout(0);
            let holder = fg::take_foreground();
            log(format!("komorebi start attempt {}: {}, took focus {}", attempt, fg::describe(), holder.got));
            append(&klog, &format!("==== {} aspiq-desktop start, attempt {}\r\n", now_string(), attempt));
            // through a hidden cmd so its output lands in komorebi.log
            let cmd = windows_dir().join(r"System32\cmd.exe");
            launch(
                &cmd.to_string_lossy(),
                &format!("/c \"\"{}\" >> \"{}\" 2>&1\"", KOMOREBI, klog.to_string_lossy()),
            );
            wait_for(3000, || is_running("komorebi"));
            sleep_ms(3000); // it gives up on AllowSetForegroundWindow within this time
            drop(holder);
            if !is_running("komorebi") {
                log("komorebi exited right after starting");
                sleep_ms(2000);
            }
        }
    } else {
        log("komorebi already running");
    }
    if !is_running("komorebi") {
        log("komorebi start gave up; the checks will run \\Komorebi\\Restart");
        return;
    }
    if !is_running("whkd") {
        launch(WHKD, "");
    }
    if !wait_for(20_000, answers) {
        log("komorebi did not answer within 20 s");
        return;
    }
    if use_aspiq_bar() {
        log(format!("komorebi answers, whkd {}", is_running("whkd")));
        if let Some(b) = bar {
            let _ = b.join();
        }
        log(format!("start done: {}", status_line()));
        return;
    }
    log(format!("komorebi answers, whkd {}; starting yasb in {} s", is_running("whkd"), YASB_LOGON_DELAY_MS / 1000));
    sleep_ms(YASB_LOGON_DELAY_MS);
    if !is_running("yasb") {
        start_yasb();
    }
    log(format!("start done: {}", status_line()));
}

fn append(p: &PathBuf, text: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = f.write_all(text.as_bytes());
    }
}

/// Launches YASB through Explorer (as the signed-in user, unelevated, not our child) and checks yasb.log for its
/// bars; kills and relaunches when they don't appear.
pub fn start_yasb() -> bool {
    if dry() {
        log("dry run: would start yasb");
        return false;
    }
    let explorer = windows_dir().join("explorer.exe");
    let yasb = yasb_exe();
    let started = std::time::Instant::now();
    let mut attempt: u32 = 0;
    loop {
        attempt += 1;
        let offset = file_len(&yasb_log());
        let t = std::time::Instant::now();
        launch(&explorer.to_string_lossy(), &format!("\"{}\"", yasb.to_string_lossy()));
        if wait_for(YASB_BARS_WITHIN_MS, || text_since(&yasb_log(), offset).contains("Created on Screen")) {
            log(format!("yasb attempt {}: bars created after {} ms", attempt, t.elapsed().as_millis()));
            return true;
        }
        log(format!(
            "yasb attempt {}: no bars after {} s, running {}; killing it",
            attempt,
            YASB_BARS_WITHIN_MS / 1000,
            is_running("yasb")
        ));
        for e in kill_all("yasb") {
            log(e);
        }
        if !wait_for(20_000, answers) {
            log("komorebi not answering after killing yasb; leaving it to the komorebi checks");
            return false;
        }
        let gap = (attempt as u64 * YASB_GAP_STEP_MS).min(YASB_GAP_MAX_MS);
        if started.elapsed().as_millis() as u64 + gap > YASB_KEEP_TRYING_MS {
            log(format!("yasb: gave up after {} tries in {} s", attempt, started.elapsed().as_secs()));
            return false;
        }
        log(format!("yasb: next try in {} s", gap / 1000));
        sleep_ms(gap);
        if is_running("yasb") {
            log("yasb: started by something else meanwhile; leaving it");
            return true;
        }
    }
}

/// Ends the bar only, waits for komorebi, starts the chosen bar again.
pub fn restart_bar() {
    if !use_aspiq_bar() {
        restart_yasb();
        return;
    }
    if dry() {
        log("dry run: would restart aspiq-bar");
        return;
    }
    for e in kill_all("aspiq-bar") {
        log(e);
    }
    let _ = std::fs::remove_file(local_app_data().join(r"AspiqBar\exited-by-user"));
    if !wait_for(20_000, answers) {
        log("aspiq-bar ended; komorebi not answering, leaving it to the komorebi checks");
        return;
    }
    sleep_ms(1000);
    start_aspiq_bar();
}

/// Ends YASB only, waits for komorebi, starts YASB again.
pub fn restart_yasb() {
    if dry() {
        log("dry run: would restart yasb");
        return;
    }
    for e in kill_all("yasb") {
        log(e);
    }
    let ok = wait_for(20_000, answers);
    log(format!("yasb ended; komorebi {}", if ok { "answers" } else { "still not answering" }));
    if !ok {
        return; // the komorebi checks take over; the Restart task starts YASB again
    }
    sleep_ms(2000);
    if !is_running("yasb") {
        start_yasb();
    }
}

/// The elevated \Komorebi\Restart task (KomorebiControl /restart): stops and starts komorebi, whkd and YASB as admin
/// (YASB still unelevated, through Explorer). Then checks YASB's bars, which that task doesn't.
pub fn restart_all() {
    if dry() {
        log("dry run: would run \\Komorebi\\Restart");
        return;
    }
    if use_aspiq_bar() {
        // the task restarts komorebi and whkd (and starts YASB, which start_aspiq_bar stops again)
        for e in kill_all("aspiq-bar") {
            log(e);
        }
        let _ = std::fs::remove_file(local_app_data().join(r"AspiqBar\exited-by-user"));
        let code = run("schtasks.exe", &["/run", "/tn", r"\Komorebi\Restart"], 15_000);
        log(format!("\\Komorebi\\Restart started, exit code {}", code));
        sleep_ms(5000); // let it stop the old komorebi before asking the new one
        if !wait_for(45_000, answers) {
            log(format!("after restart: komorebi not answering; {}", status_line()));
            return;
        }
        // the task starts YASB once komorebi answers: give it the moment, then take over
        wait_for(10_000, || is_running("yasb"));
        start_aspiq_bar();
        log(format!("after restart: {}", status_line()));
        return;
    }
    let offset = file_len(&yasb_log());
    let code = run("schtasks.exe", &["/run", "/tn", r"\Komorebi\Restart"], 15_000);
    log(format!("\\Komorebi\\Restart started, exit code {}", code));
    // KomorebiControl stops everything, starts komorebi, waits for it, then YASB: give it time, then look for bars
    let bars = wait_for(45_000, || text_since(&yasb_log(), offset).contains("Created on Screen"));
    if bars {
        log(format!("after restart: bars created; {}", status_line()));
    } else if answers() {
        log("after restart: komorebi answers but yasb has no bars; restarting yasb");
        restart_yasb();
    } else {
        log(format!("after restart: komorebi not answering; {}", status_line()));
    }
}

/// Stops YASB, komorebi (restoring hidden windows) and whkd. Unelevated, so an elevated komorebi is stopped through
/// the \Komorebi\Stop task.
pub fn stop_all() {
    if dry() {
        log("dry run: would stop everything");
        return;
    }
    for e in kill_all("aspiq-bar") {
        log(e);
    }
    let code = run("schtasks.exe", &["/run", "/tn", r"\Komorebi\Stop"], 15_000);
    log(format!("\\Komorebi\\Stop started, exit code {}", code));
    wait_for(20_000, || !is_running("komorebi") && !is_running("yasb"));
    if is_running("yasb") {
        run(&yasbc_exe().to_string_lossy(), &["stop"], 10_000);
    }
    log(format!("stopped: {}", status_line()));
}

// ---- checks ----

/// True if any top-level window of the bar's process is not responding (IsHungAppWindow: no messages for 5 s).
fn bar_hung() -> bool {
    let pids = pids_of(bar_name());
    if pids.is_empty() {
        return false;
    }
    struct Ctx {
        pids: Vec<u32>,
        hung: bool,
    }
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> BOOL {
        let ctx = &mut *(l as *mut Ctx);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        if ctx.pids.contains(&pid) && IsHungAppWindow(h) != 0 {
            ctx.hung = true;
            return 0;
        }
        1
    }
    let mut ctx = Ctx { pids, hung: false };
    unsafe { EnumWindows(Some(cb), &mut ctx as *mut Ctx as LPARAM) };
    ctx.hung
}

/// Top-level windows that are not responding, for the log.
fn hung_windows() -> String {
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> BOOL {
        if IsHungAppWindow(h) == 0 {
            return 1;
        }
        let out = &mut *(l as *mut String);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        let mut cls = [0u16; 256];
        let n = GetClassNameW(h, cls.as_mut_ptr(), 256) as usize;
        out.push_str(&format!(" [{} pid {} class {}]", process_name(pid), pid, String::from_utf16_lossy(&cls[..n])));
        1
    }
    let mut s = String::new();
    unsafe { EnumWindows(Some(cb), &mut s as *mut String as LPARAM) };
    if s.is_empty() { "; no hung windows".into() } else { format!("; hung windows:{}", s) }
}

/// The check loop; never returns.
pub fn watch() {
    sleep_ms(STARTUP_GRACE_MS);
    let mut failures = 0u32;
    let mut bar_missing = 0u32;
    let mut yasb_hung_count = 0u32;
    loop {
        if PAUSED.load(Ordering::Relaxed) {
            failures = 0;
            yasb_hung_count = 0;
            sleep_ms(INTERVAL_MS);
            continue;
        }
        // Something from the menu is running: wait for it
        let guard = match OP.try_lock() {
            Ok(g) => g,
            Err(_) => {
                sleep_ms(2000);
                continue;
            }
        };

        // a hung bar first: it freezes komorebi (both bars follow its event pipe), and restarting only the bar is quicker
        if bar_hung() {
            yasb_hung_count += 1;
            log(format!("{} not responding ({}/{})", bar_name(), yasb_hung_count, YASB_FAILURES_TO_RESTART));
            if yasb_hung_count >= YASB_FAILURES_TO_RESTART {
                log("bar hung: restarting only the bar");
                restart_bar();
                yasb_hung_count = 0;
                failures = 0;
                drop(guard);
                sleep_ms(YASB_RESTART_GRACE_MS);
                continue;
            }
        } else if yasb_hung_count > 0 {
            log("bar responding again");
            yasb_hung_count = 0;
        }

        // the Rust bar gone (crashed, or ended by something) while komorebi runs: start it again, unless closed from its menu
        if use_aspiq_bar() && !dry() && !is_running("aspiq-bar") && !aspiq_bar_closed_by_user() && is_running("komorebi") {
            bar_missing += 1;
            log(format!("aspiq-bar is not running ({}/2)", bar_missing));
            if bar_missing >= 2 {
                start_aspiq_bar();
                bar_missing = 0;
            }
        } else {
            bar_missing = 0;
        }

        let komorebi_up = is_running("komorebi");
        if !komorebi_up && !is_running("whkd") {
            failures = 0; // both stopped on purpose, or not started yet: leave it alone
        } else if !komorebi_up {
            // whkd without komorebi: komorebi died, not a deliberate stop
            failures += 1;
            log(format!("komorebi is not running but whkd is ({}/{})", failures, FAILURES_TO_RESTART));
        } else if answers() {
            if failures > 0 {
                log(format!("komorebi answered again after {} missed check(s)", failures));
            }
            failures = 0;
        } else {
            failures += 1;
            log(format!("komorebi did not answer ({}/{}){}", failures, FAILURES_TO_RESTART, hung_windows()));
        }
        if failures >= FAILURES_TO_RESTART {
            log("komorebi frozen or gone: running \\Komorebi\\Restart");
            restart_all();
            failures = 0;
            drop(guard);
            sleep_ms(RESTART_GRACE_MS);
            continue;
        }
        drop(guard);
        sleep_ms(if failures > 0 || yasb_hung_count > 0 { 3000 } else { INTERVAL_MS });
    }
}
