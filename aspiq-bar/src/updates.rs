// AvailableUpdates (specs/FrameUtilities.md 5.10): Windows Update (its COM API, through a hidden PowerShell) and
// winget (`winget upgrade`, table parsed by its header's columns), checked in the background shortly after start
// and then every few hours. Skipped versions are shared with YASB's skipped.json.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, SystemTime};

const NO_WINDOW: u32 = 0x0800_0000;
const NEW_CONSOLE: u32 = 0x0000_0010;
const FIRST_CHECK: Duration = Duration::from_secs(20);
const INTERVAL: Duration = Duration::from_secs(3 * 3600);

#[derive(Clone, Debug, Default)]
pub struct Update {
    pub source: String,
    pub id: String,
    pub name: String,
    pub installed: String,
    pub available: String,
    pub category: String,
    pub kb: String,
    pub downloaded: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Updates {
    pub updates: Vec<Update>,
    pub restart_required: bool,
    pub checking: bool,
    pub checked: Option<SystemTime>,
}

struct State {
    data: Updates,
    started: bool,
    /// sources to check now ("" = all)
    asked: Option<String>,
}

static STATE: Mutex<State> = Mutex::new(State { data: Updates { updates: Vec::new(), restart_required: false, checking: false, checked: None }, started: false, asked: None });
static WAKE: Condvar = Condvar::new();

pub fn get() -> Updates {
    start();
    let mut d = STATE.lock().unwrap().data.clone();
    let skipped = skipped();
    d.updates.retain(|u| skipped.get(&u.source).and_then(|s| s.get(&u.id)).and_then(|v| v["version"].as_str()) != Some(u.available.as_str()) || u.available.is_empty());
    d
}

/// Checks again now ("" = every source).
pub fn check(source: &str) {
    start();
    STATE.lock().unwrap().asked = Some(source.to_string());
    WAKE.notify_all();
}

fn start() {
    let mut s = STATE.lock().unwrap();
    if s.started {
        return;
    }
    s.started = true;
    std::thread::spawn(|| {
        let mut wait = FIRST_CHECK;
        loop {
            let asked = {
                let s = STATE.lock().unwrap();
                let (mut s, _) = WAKE.wait_timeout_while(s, wait, |s| s.asked.is_none()).unwrap();
                s.data.checking = true;
                s.asked.take().unwrap_or_default()
            };
            crate::host::notify();
            if asked.is_empty() || asked == "windows" {
                let (list, restart) = windows_updates();
                let mut s = STATE.lock().unwrap();
                s.data.updates.retain(|u| u.source != "windows");
                s.data.updates.extend(list);
                s.data.restart_required = restart;
            }
            if asked.is_empty() || asked == "winget" {
                let list = winget_updates();
                let mut s = STATE.lock().unwrap();
                s.data.updates.retain(|u| u.source != "winget");
                s.data.updates.extend(list);
            }
            {
                let mut s = STATE.lock().unwrap();
                s.data.checking = false;
                s.data.checked = Some(SystemTime::now());
            }
            crate::host::notify();
            wait = INTERVAL;
        }
    });
}

fn run_hidden(exe: &str, args: &[&str]) -> String {
    Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

fn windows_updates() -> (Vec<Update>, bool) {
    let script = r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8
try { $r=(New-Object -ComObject Microsoft.Update.Session).CreateUpdateSearcher().Search("IsInstalled=0 and IsHidden=0")
foreach($u in $r.Updates){ $c=($u.Categories | Where-Object {$_.Type -eq 'UpdateClassification'} | Select-Object -First 1).Name
"U`t$($u.Identity.UpdateID)`t$($u.Title)`t$(($u.KBArticleIDs | ForEach-Object {"KB$_"}) -join ', ')`t$c`t$($u.IsDownloaded)" } } catch {}
try { "R`t$((New-Object -ComObject Microsoft.Update.SystemInfo).RebootRequired)" } catch {}"#;
    let out = run_hidden("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", script]);
    let mut list = Vec::new();
    let mut restart = false;
    for l in out.lines() {
        let f: Vec<&str> = l.trim_end().split('\t').collect();
        match f.as_slice() {
            ["U", id, title, kb, cat, dl] => list.push(Update {
                source: "windows".into(),
                id: id.to_string(),
                name: title.to_string(),
                kb: kb.to_string(),
                category: cat.to_string(),
                downloaded: dl.eq_ignore_ascii_case("true"),
                ..Default::default()
            }),
            ["R", r] => restart = r.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    (list, restart)
}

/// winget's upgrade table, by the columns of its header line (the line above the dashes).
fn winget_updates() -> Vec<Update> {
    let out = run_hidden("winget.exe", &["upgrade", "--include-unknown", "--accept-source-agreements", "--disable-interactivity"]);
    parse_winget(&out)
}

fn parse_winget(out: &str) -> Vec<Update> {
    // progress spinners rewrite the line with \r: keep what was written last
    let lines: Vec<Vec<char>> = out.split('\n').map(|l| l.trim_end_matches('\r').rsplit('\r').next().unwrap_or("").chars().collect()).collect();
    let Some(dash) = lines.iter().position(|l| l.len() > 10 && l.iter().all(|&c| c == '-')) else { return Vec::new() };
    if dash == 0 {
        return Vec::new();
    }
    let header = &lines[dash - 1];
    let mut starts = Vec::new();
    for (i, c) in header.iter().enumerate() {
        if !c.is_whitespace() && (i == 0 || header[i - 1].is_whitespace()) {
            starts.push(i);
        }
    }
    if starts.len() < 4 {
        return Vec::new();
    }
    let col = |l: &[char], k: usize| -> String {
        let a = starts[k].min(l.len());
        let b = starts.get(k + 1).copied().unwrap_or(l.len()).min(l.len());
        l[a..b].iter().collect::<String>().trim().to_string()
    };
    let mut v = Vec::new();
    for l in &lines[dash + 1..] {
        if l.iter().all(|c| c.is_whitespace()) || l.len() < starts[3] {
            break;
        }
        let (name, id, installed, available) = (col(l, 0), col(l, 1), col(l, 2), col(l, 3));
        if id.is_empty() || available.is_empty() {
            continue;
        }
        v.push(Update { source: "winget".into(), id, name, installed, available, ..Default::default() });
    }
    v
}

fn skipped_path() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"YASB\services\updates\skipped.json")
}

fn skipped() -> serde_json::Map<String, serde_json::Value> {
    std::fs::read_to_string(skipped_path()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

/// Skips this version of an update.
pub fn skip(u: &Update) {
    let mut all = skipped();
    let src = all.entry(u.source.clone()).or_insert_with(|| serde_json::json!({}));
    if let Some(o) = src.as_object_mut() {
        o.insert(u.id.clone(), serde_json::json!({ "name": u.name, "version": u.available }));
    }
    let _ = std::fs::create_dir_all(skipped_path().parent().unwrap());
    let _ = std::fs::write(skipped_path(), serde_json::to_string_pretty(&serde_json::Value::Object(all)).unwrap_or_default());
    crate::host::notify();
}

/// Installs updates: Windows opens its settings page; winget upgrades in a new console, then checks again.
pub fn install(source: &str, ids: &[(String, String)]) {
    if source == "windows" {
        crate::apps::open("ms-settings:windowsupdate", "");
        return;
    }
    let mut script = String::from("$Host.UI.RawUI.WindowTitle = 'Aspiq: winget updates'; ");
    for (id, name) in ids {
        let q = |s: &str| s.replace('\'', "''");
        script += &format!(
            "Write-Host '>> Upgrading {}' -ForegroundColor Cyan; winget upgrade --id '{}' --exact --accept-source-agreements --accept-package-agreements --disable-interactivity; ",
            q(name),
            q(id)
        );
    }
    script += "Write-Host ''; Read-Host 'Done. Press Enter to close'";
    let child = Command::new("powershell.exe").args(["-NoLogo", "-NoProfile", "-Command", &script]).creation_flags(NEW_CONSOLE).spawn();
    if let Ok(mut c) = child {
        std::thread::spawn(move || {
            let _ = c.wait();
            check("winget");
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn winget_table() {
        let out = "  - \r  \\ \rName                Id                          Version       Available     Source\r\n----------------------------------------------------------------------------------\r\nEpic Games Launcher EpicGames.EpicGamesLauncher 0.137.0       1.3.210.0     winget\r\nMicrosoft Edge      Microsoft.Edge              159.0.4402.55 159.0.4402.70 winget\r\n2 upgrades available.\r\n";
        let v = super::parse_winget(out);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].name, "Epic Games Launcher");
        assert_eq!(v[1].id, "Microsoft.Edge");
        assert_eq!(v[1].available, "159.0.4402.70");
    }
}
