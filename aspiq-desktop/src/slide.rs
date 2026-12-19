// workspace-slide (the Hyprland-style workspace animation, still the PowerShell/WPF script for now): started hidden
// as a console-less powershell (CREATE_NO_WINDOW, so Windows Terminal never opens), and started again
// if it exits. The script exits at once when another copy already runs, so quick exits back off instead of looping.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::util::*;

pub fn script() -> PathBuf {
    user_profile().join(r".config\workspace-slide\workspace-slide.ps1")
}

pub fn style_path() -> PathBuf {
    user_profile().join(r".config\workspace-slide\style")
}

/// "slide" or "instant", as the YASB komorebi panel's toggle writes it.
pub fn style() -> String {
    std::fs::read_to_string(style_path()).map(|s| s.trim().to_string()).unwrap_or_else(|_| "slide".into())
}

pub fn set_style(s: &str) {
    if let Err(e) = std::fs::write(style_path(), s) {
        log(format!("could not write slide style: {}", e));
    }
}

fn spawn() -> Option<Child> {
    let s = script();
    if !s.exists() {
        log(format!("workspace-slide not found at {}", s.display()));
        return None;
    }
    // Straight to powershell with CREATE_NO_WINDOW: no console, so no window (conhost --headless exits at once
    // when it is started without console handles, as it is from this GUI app).
    let ps = windows_dir().join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let r = Command::new(ps)
        .raw_arg(format!(
            "-NoProfile -STA -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{}\"",
            s.display()
        ))
        .current_dir(user_profile())
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match r {
        Ok(c) => Some(c),
        Err(e) => {
            log(format!("could not start workspace-slide: {}", e));
            None
        }
    }
}

/// Keeps workspace-slide running; never returns.
pub fn keep_running() {
    let mut quick_exits = 0u32;
    loop {
        let started = Instant::now();
        let Some(mut child) = spawn() else { return };
        log(format!("workspace-slide started (pid {})", child.id()));
        let status = child.wait();
        let lived = started.elapsed();
        log(format!("workspace-slide exited ({:?}) after {} s", status.ok().and_then(|s| s.code()), lived.as_secs()));
        if lived < Duration::from_secs(15) {
            quick_exits += 1;
            if quick_exits >= 3 {
                log("workspace-slide exits right after starting (another copy running?); not starting it again");
                return;
            }
        } else {
            quick_exits = 0;
        }
        sleep_ms(3000);
    }
}
