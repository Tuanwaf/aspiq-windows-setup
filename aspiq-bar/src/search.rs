// The launcher's search (YASB Quick Launch, specs/FrameLauncher.md 6): apps (Start menu shortcuts and packaged apps,
// fuzzy tiers + launch history), files under "/", a calculator under "=", system commands under ">" and web searches
// under "?". App and file lists are built on worker threads; results are capped at 50.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub const MAX_RESULTS: usize = 50;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Start menu shortcut path, or "UWP::<aumid>"
    App,
    File,
    /// The value to copy
    Calc(String),
    System(&'static str),
    Web(String),
    Message,
    Loading,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub kind: Kind,
    pub title: String,
    pub path: String,
    /// A shell parsing name to take the icon from
    pub icon: String,
    /// A glyph (Material Symbols) instead of an icon
    pub glyph: Option<u32>,
}

impl Item {
    /// Action ids shown as buttons (run first).
    pub fn actions(&self) -> Vec<&'static str> {
        match self.kind {
            Kind::App if !self.path.starts_with("UWP::") => vec!["run", "run_as_admin", "run_as_diff_user", "open_file_location", "copy_path"],
            Kind::App | Kind::File | Kind::Calc(_) | Kind::System(_) | Kind::Web(_) => vec!["run"],
            _ => vec![],
        }
    }

    /// Context menu items: (id, label).
    pub fn menu(&self) -> Vec<(&'static str, &'static str)> {
        match self.kind {
            Kind::App if self.path.starts_with("UWP::") => vec![("copy_app_id", "Copy App ID"), ("remove_from_recent", "Remove from recent"), ("uninstall", "Uninstall")],
            Kind::App => vec![
                ("run_as_admin", "Run as administrator"),
                ("run_as_diff_user", "Run as different user"),
                ("open_file_location", "Open file location"),
                ("copy_path", "Copy path"),
                ("remove_from_recent", "Remove from recent"),
                ("uninstall", "Uninstall"),
            ],
            Kind::File => vec![("reveal_in_explorer", "Show in folder"), ("copy_path", "Copy path")],
            _ => vec![],
        }
    }
}

fn wide(s: &str) -> HSTRING {
    HSTRING::from(s)
}

pub fn shell_exec(verb: &str, file: &str, params: &str) {
    unsafe {
        let (v, f, p) = (wide(verb), wide(file), wide(params));
        ShellExecuteW(None, PCWSTR(v.as_ptr()), PCWSTR(f.as_ptr()), if params.is_empty() { PCWSTR::null() } else { PCWSTR(p.as_ptr()) }, PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// Selects a file in Explorer (a folder opens).
pub fn reveal(path: &str) {
    if Path::new(path).is_dir() {
        shell_exec("open", "explorer.exe", &format!("\"{path}\""));
    } else {
        shell_exec("open", "explorer.exe", &format!("/select,\"{path}\""));
    }
}

// ---------------------------------------------------------------- apps

#[derive(Clone, Debug)]
struct App {
    name: String,
    path: String,
    /// lower-case name, CamelCase-split words, initials
    lower: String,
    words: Vec<String>,
    initials: String,
}

static APPS: Mutex<(Vec<App>, Option<Instant>, bool)> = Mutex::new((Vec::new(), None, false));

const SKIP: [&str; 8] = ["uninstall", "installer", "help", "readme", "documentation", "license", "setup", "administrative tools"];

fn split_words(name: &str) -> Vec<String> {
    // CamelCase boundaries, then spaces and punctuation
    let c: Vec<char> = name.chars().collect();
    let mut s = String::new();
    for i in 0..c.len() {
        if i > 0 {
            let (a, b) = (c[i - 1], c[i]);
            let next_lower = c.get(i + 1).is_some_and(|n| n.is_lowercase());
            if (a.is_lowercase() && b.is_uppercase()) || (a.is_uppercase() && b.is_uppercase() && next_lower) {
                s.push(' ');
            }
        }
        s.push(c[i]);
    }
    s.split(|ch: char| ch.is_whitespace() || "-_.()&+,".contains(ch)).filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect()
}

fn make_app(name: String, path: String) -> App {
    let words = split_words(&name);
    let initials = words.iter().filter_map(|w| w.chars().next()).collect();
    App { lower: name.to_lowercase(), words, initials, name, path }
}

fn skipped(name: &str) -> bool {
    let l = name.to_lowercase();
    l.contains("administrative tools") || l.split(|c: char| !c.is_alphanumeric()).any(|w| SKIP[..7].contains(&w))
}

fn walk_shortcuts(dir: &Path, out: &mut Vec<App>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk_shortcuts(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk") || x.eq_ignore_ascii_case("url")) {
            let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if !name.is_empty() && !skipped(&name) {
                out.push(make_app(name, p.to_string_lossy().into_owned()));
            }
        }
    }
}

/// Packaged apps from shell:AppsFolder: (name, aumid).
unsafe fn packaged_apps() -> Vec<(String, String)> {
    let mut v = Vec::new();
    let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&wide("shell:AppsFolder"), None) else { return v };
    let Ok(en) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return v };
    loop {
        let mut items = [None];
        let mut got = 0u32;
        if en.Next(&mut items, Some(&mut got)).is_err() || got == 0 {
            break;
        }
        let Some(item) = items[0].take() else { break };
        let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok().map(|p| {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            s
        });
        let parse = item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).ok().map(|p| {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            s
        });
        if let (Some(n), Some(p)) = (name, parse) {
            if p.contains('!') && !p.contains('\\') {
                v.push((n, p));
            }
        }
    }
    v
}

fn build_apps() -> Vec<App> {
    let mut out = Vec::new();
    for base in [std::env::var_os("APPDATA"), std::env::var_os("ProgramData")].into_iter().flatten() {
        walk_shortcuts(&PathBuf::from(base).join(r"Microsoft\Windows\Start Menu"), &mut out);
    }
    let mut names: std::collections::HashSet<String> = out.iter().map(|a| a.lower.clone()).collect();
    for (name, aumid) in unsafe { packaged_apps() } {
        if !skipped(&name) && names.insert(name.to_lowercase()) {
            out.push(make_app(name, format!("UWP::{aumid}")));
        }
    }
    // the same name from both Start menus: keep one
    let mut seen = std::collections::HashSet::new();
    out.retain(|a| seen.insert((a.lower.clone(), a.path.to_lowercase())));
    out
}

/// Builds (or refreshes, if older than a minute) the app list in the background.
pub fn refresh_apps() {
    let mut a = APPS.lock().unwrap();
    if a.2 || a.1.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
        return;
    }
    a.2 = true;
    std::thread::spawn(|| {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let list = build_apps();
        let mut a = APPS.lock().unwrap();
        *a = (list, Some(Instant::now()), false);
        drop(a);
        crate::host::notify();
    });
}

/// Fuzzy tiers 6..1 (None = no match).
fn fuzzy(q: &str, a: &App) -> Option<u32> {
    if q.is_empty() {
        return None;
    }
    if a.initials == q {
        return Some(6);
    }
    if q.len() > 1 && a.initials.starts_with(q) {
        return Some(5);
    }
    if a.lower.starts_with(q) {
        return Some(4);
    }
    if a.words.iter().any(|w| w.starts_with(q)) {
        return Some(3);
    }
    if a.lower.contains(q) {
        return Some(2);
    }
    let mut it = a.lower.chars();
    if q.chars().all(|c| it.any(|x| x == c)) {
        return Some(1);
    }
    None
}

fn recent_path() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"YASB\services\quick_launch\recent.json")
}

fn recent() -> serde_json::Map<String, serde_json::Value> {
    std::fs::read_to_string(recent_path()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

fn now_s() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn boost(entry: Option<&serde_json::Value>) -> f32 {
    let Some(e) = entry else { return 0.0 };
    let count = e["count"].as_f64().unwrap_or(0.0) as f32;
    let hours = ((now_s() - e["last_used"].as_f64().unwrap_or(0.0)) / 3600.0) as f32;
    let recency = if hours <= 1.0 { 1.5 } else if hours >= 168.0 { 0.0 } else { 1.5 * (1.0 - (hours.ln() / 168f32.ln())) };
    ((1.0 + count).ln() * 0.8 + recency).min(3.0)
}

fn record(name: &str, path: &str) {
    let mut r = recent();
    let key = format!("{name}::{path}");
    let count = r.get(&key).and_then(|e| e["count"].as_u64()).unwrap_or(0) + 1;
    r.insert(key, serde_json::json!({ "name": name, "path": path, "count": count, "last_used": now_s() }));
    let _ = std::fs::create_dir_all(recent_path().parent().unwrap());
    let _ = std::fs::write(recent_path(), serde_json::to_string_pretty(&serde_json::Value::Object(r)).unwrap_or_default());
}

fn app_item(a: &App) -> Item {
    let icon = match a.path.strip_prefix("UWP::") {
        Some(aumid) => format!("shell:AppsFolder\\{aumid}"),
        None => a.path.clone(),
    };
    Item { kind: Kind::App, title: a.name.clone(), path: a.path.clone(), icon, glyph: None }
}

fn search_apps(q: &str) -> Vec<Item> {
    let q = q.trim().to_lowercase();
    let apps = APPS.lock().unwrap();
    let r = recent();
    let mut scored: Vec<(f32, &App)> = apps
        .0
        .iter()
        .filter_map(|a| fuzzy(&q, a).map(|s| (s as f32 + boost(r.get(&format!("{}::{}", a.name, a.path))), a)))
        .collect();
    scored.sort_by(|x, y| y.0.partial_cmp(&x.0).unwrap_or(std::cmp::Ordering::Equal).then(x.1.name.cmp(&y.1.name)));
    scored.into_iter().take(MAX_RESULTS).map(|(_, a)| app_item(a)).collect()
}

// ---------------------------------------------------------------- calculator

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn eat(&mut self, t: &str) -> bool {
        self.ws();
        if self.s[self.i..].starts_with(t.as_bytes()) {
            self.i += t.len();
            true
        } else {
            false
        }
    }
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        loop {
            if self.eat("+") {
                v += self.term()?;
            } else if self.eat("-") {
                v -= self.term()?;
            } else {
                return Some(v);
            }
        }
    }
    fn term(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        loop {
            if self.eat("//") {
                v = (v / self.unary()?).floor();
            } else if self.eat("*") && !self.s[..self.i].ends_with(b"**") {
                v *= self.unary()?;
            } else if self.eat("/") {
                v /= self.unary()?;
            } else if self.eat("%") {
                // "15% of 200"
                if self.eat("of") {
                    v = v / 100.0 * self.unary()?;
                } else {
                    let m = self.unary()?;
                    v = v.rem_euclid(m);
                }
            } else {
                return Some(v);
            }
        }
    }
    fn unary(&mut self) -> Option<f64> {
        if self.eat("-") {
            return Some(-self.unary()?);
        }
        if self.eat("+") {
            return self.unary();
        }
        self.power()
    }
    fn power(&mut self) -> Option<f64> {
        let b = self.atom()?;
        if self.eat("**") || self.eat("^") {
            let e = self.unary()?;
            if e.abs() > 10_000.0 {
                return None;
            }
            return Some(b.powf(e));
        }
        Some(b)
    }
    fn atom(&mut self) -> Option<f64> {
        self.ws();
        if self.eat("(") {
            let v = self.expr()?;
            return self.eat(")").then_some(v);
        }
        let start = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.') {
            self.i += 1;
        }
        if self.i > start {
            return std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok();
        }
        while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_') {
            self.i += 1;
        }
        let name = std::str::from_utf8(&self.s[start..self.i]).ok()?.to_lowercase();
        match name.as_str() {
            "pi" => return Some(std::f64::consts::PI),
            "e" => return Some(std::f64::consts::E),
            "tau" => return Some(std::f64::consts::TAU),
            "" => return None,
            _ => {}
        }
        if !self.eat("(") {
            return None;
        }
        let a = self.expr()?;
        let b = if self.eat(",") { Some(self.expr()?) } else { None };
        if !self.eat(")") {
            return None;
        }
        Some(match (name.as_str(), b) {
            ("sqrt", None) => a.sqrt(),
            ("log", None) => a.ln(),
            ("log", Some(base)) => a.log(base),
            ("log10", None) => a.log10(),
            ("log2", None) => a.log2(),
            ("exp", None) => a.exp(),
            ("sin", None) => a.sin(),
            ("cos", None) => a.cos(),
            ("tan", None) => a.tan(),
            ("asin", None) => a.asin(),
            ("acos", None) => a.acos(),
            ("atan", None) => a.atan(),
            ("abs", None) => a.abs(),
            ("floor", None) => a.floor(),
            ("ceil", None) => a.ceil(),
            ("round", None) => a.round(),
            ("round", Some(n)) => (a * 10f64.powf(n)).round() / 10f64.powf(n),
            ("factorial", None) if (0.0..=170.0).contains(&a) && a.fract() == 0.0 => (1..=a as u64).map(|x| x as f64).product(),
            ("degrees", None) => a.to_degrees(),
            ("radians", None) => a.to_radians(),
            _ => return None,
        })
    }
}

pub fn calc(expr: &str) -> Option<f64> {
    let mut p = Parser { s: expr.as_bytes(), i: 0 };
    let v = p.expr()?;
    p.ws();
    (p.i == p.s.len() && v.is_finite()).then_some(v)
}

fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        let s = format!("{:.10}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn looks_like_math(q: &str) -> bool {
    q.chars().any(|c| c.is_ascii_digit()) && q.chars().any(|c| "+-*/%^".contains(c)) && q.chars().all(|c| c.is_ascii_digit() || " .+-*/%^()".contains(c))
}

fn calc_items(q: &str) -> Vec<Item> {
    let q = q.trim();
    let msg = |t: &str| Item { kind: Kind::Message, title: t.into(), path: String::new(), icon: String::new(), glyph: Some(0xea5f) };
    if q.is_empty() {
        return vec![msg("Type a math expression"), msg("e.g. 2+2, sqrt(144), 15% of 200")];
    }
    match calc(q) {
        Some(v) => {
            let s = fmt_num(v);
            vec![Item { kind: Kind::Calc(s.clone()), title: format!("{q} = {s}"), path: String::new(), icon: String::new(), glyph: Some(0xea5f) }]
        }
        None => vec![msg("Continue typing a valid expression")],
    }
}

// ---------------------------------------------------------------- system, web

const SYSTEM: [(&str, &str, u32, &[&str]); 8] = [
    ("shutdown", "Shutdown", 0xe8ac, &["shut down", "power off", "turn off"]),
    ("restart", "Restart", 0xf053, &["reboot"]),
    ("sleep", "Sleep", 0xef44, &["stand by", "standby"]),
    ("hibernate", "Hibernate", 0xf001, &[]),
    ("lock", "Lock", 0xe897, &["lock screen"]),
    ("signout", "Sign out", 0xe9ba, &["log out", "logout", "log off", "logoff"]),
    ("force_shutdown", "Force Shutdown", 0xe8ac, &["force shut down"]),
    ("force_restart", "Force Restart", 0xf053, &["force reboot"]),
];

fn system_items(q: &str) -> Vec<Item> {
    let q = q.trim().to_lowercase();
    SYSTEM
        .iter()
        .filter(|(_, name, _, keys)| q.is_empty() || name.to_lowercase().starts_with(&q) || name.to_lowercase().contains(&q) || keys.iter().any(|k| k.starts_with(&q) || k.contains(&q)))
        .map(|(id, name, glyph, _)| Item { kind: Kind::System(id), title: name.to_string(), path: String::new(), icon: String::new(), glyph: Some(*glyph) })
        .collect()
}

const ENGINES: [(&str, &str); 10] = [
    ("Google", "https://www.google.com/search?q={}"),
    ("Bing", "https://www.bing.com/search?q={}"),
    ("Brave", "https://search.brave.com/search?q={}"),
    ("DuckDuckGo", "https://duckduckgo.com/?q={}"),
    ("Wikipedia", "https://en.wikipedia.org/w/index.php?search={}"),
    ("GitHub", "https://github.com/search?q={}"),
    ("YouTube", "https://www.youtube.com/results?search_query={}"),
    ("Reddit", "https://www.reddit.com/search/?q={}"),
    ("X", "https://twitter.com/search?q={}"),
    ("Stack Overflow", "https://stackoverflow.com/search?q={}"),
];

fn quote_plus(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => o.push(b as char),
            b' ' => o.push('+'),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

fn web_items(q: &str) -> Vec<Item> {
    let q = q.trim();
    if q.is_empty() {
        return vec![Item { kind: Kind::Message, title: "Type your search query".into(), path: String::new(), icon: String::new(), glyph: Some(0xe894) }];
    }
    ENGINES
        .iter()
        .map(|(name, url)| Item { kind: Kind::Web(url.replace("{}", &quote_plus(q))), title: format!("Search {name}"), path: String::new(), icon: String::new(), glyph: Some(0xe894) })
        .collect()
}

// ---------------------------------------------------------------- files

static FILE_QUERY: AtomicU64 = AtomicU64::new(0);
static FILES: Mutex<(u64, Vec<Item>, bool)> = Mutex::new((0, Vec::new(), false));

const SKIP_DIRS: [&str; 14] = ["$recycle.bin", "system volume information", "windows", "programdata", "node_modules", "__pycache__", ".git", ".cache", "site-packages", "appdata", "$windows.~bt", "$windows.~ws", "recovery", "msocache"];

fn file_search(q: String, id: u64) {
    std::thread::spawn(move || {
        let lq = q.to_lowercase();
        let wild = lq.contains('*') || lq.contains('?');
        let matches = |name: &str| {
            let n = name.to_lowercase();
            if wild {
                glob(&lq, &n)
            } else {
                n.contains(&lq)
            }
        };
        let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
        let mut queue: std::collections::VecDeque<PathBuf> = ["Desktop", "Downloads", "Documents", "Pictures", "Videos", "Music"].iter().map(|d| profile.join(d)).collect();
        for d in b'C'..=b'Z' {
            let root = format!("{}:\\", d as char);
            let w = wide(&root);
            if unsafe { windows::Win32::Storage::FileSystem::GetDriveTypeW(PCWSTR(w.as_ptr())) } == 3 {
                queue.push_back(PathBuf::from(root));
            }
        }
        let started = Instant::now();
        let mut found = Vec::new();
        let mut seen = std::collections::HashSet::new();
        while let Some(dir) = queue.pop_front() {
            if FILE_QUERY.load(Ordering::SeqCst) != id || found.len() >= MAX_RESULTS || started.elapsed() > Duration::from_secs(8) {
                break;
            }
            if !seen.insert(dir.to_string_lossy().to_lowercase()) {
                continue;
            }
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            let mut batch = Vec::new();
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_dir() && !ft.is_symlink() && !SKIP_DIRS.contains(&name.to_lowercase().as_str()) && !name.starts_with('.') {
                    queue.push_back(e.path());
                }
                if matches(&name) {
                    let p = e.path().to_string_lossy().into_owned();
                    batch.push(Item { kind: Kind::File, title: name, icon: p.clone(), path: p, glyph: None });
                }
            }
            if !batch.is_empty() {
                found.extend(batch);
                found.truncate(MAX_RESULTS);
                let mut f = FILES.lock().unwrap();
                if f.0 == id {
                    f.1 = found.clone();
                }
                drop(f);
                crate::host::notify();
            }
        }
        let mut f = FILES.lock().unwrap();
        if f.0 == id {
            f.1 = found;
            f.2 = false;
        }
        drop(f);
        crate::host::notify();
    });
}

fn glob(p: &str, s: &str) -> bool {
    let (p, s): (Vec<char>, Vec<char>) = (p.chars().collect(), s.chars().collect());
    let (mut i, mut j, mut star, mut mark) = (0, 0, None, 0);
    while j < s.len() {
        if i < p.len() && (p[i] == '?' || p[i] == s[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some(i);
            mark = j;
            i += 1;
        } else if let Some(st) = star {
            i = st + 1;
            mark += 1;
            j = mark;
        } else {
            return false;
        }
    }
    while i < p.len() && p[i] == '*' {
        i += 1;
    }
    i == p.len()
}

// ---------------------------------------------------------------- the query

/// The results for a query (files arrive later: call again after a host notify).
pub fn query(text: &str) -> Vec<Item> {
    if let Some(q) = text.strip_prefix('/') {
        let q = q.trim().to_string();
        if q.is_empty() {
            FILE_QUERY.fetch_add(1, Ordering::SeqCst);
            return vec![Item { kind: Kind::Message, title: "Type to search files".into(), path: String::new(), icon: String::new(), glyph: Some(0xe8b6) }];
        }
        let mut f = FILES.lock().unwrap();
        let key = HASH.with(|h| h.borrow().get(&q).copied());
        match key {
            Some(id) if f.0 == id => {
                let mut v = f.1.clone();
                if f.2 {
                    v.push(Item { kind: Kind::Loading, title: "Searching…".into(), path: String::new(), icon: String::new(), glyph: None });
                }
                v
            }
            _ => {
                let id = FILE_QUERY.fetch_add(1, Ordering::SeqCst) + 1;
                HASH.with(|h| {
                    let mut h = h.borrow_mut();
                    h.clear();
                    h.insert(q.clone(), id);
                });
                *f = (id, Vec::new(), true);
                drop(f);
                file_search(q, id);
                vec![Item { kind: Kind::Loading, title: "Searching…".into(), path: String::new(), icon: String::new(), glyph: None }]
            }
        }
    } else if let Some(q) = text.strip_prefix('=') {
        calc_items(q)
    } else if let Some(q) = text.strip_prefix('>') {
        system_items(q)
    } else if let Some(q) = text.strip_prefix('?') {
        web_items(q)
    } else {
        let mut v = Vec::new();
        if looks_like_math(text) {
            if let Some(Item { kind: Kind::Calc(s), .. }) = calc_items(text).into_iter().next() {
                v.push(Item { kind: Kind::Calc(s.clone()), title: format!("{} = {s}", text.trim()), path: String::new(), icon: String::new(), glyph: Some(0xea5f) });
            }
        }
        v.extend(search_apps(text));
        v.truncate(MAX_RESULTS);
        v
    }
}

thread_local! {
    static HASH: std::cell::RefCell<HashMap<String, u64>> = std::cell::RefCell::new(HashMap::new());
}

/// Ends a file search (the launcher closed).
pub fn cancel() {
    FILE_QUERY.fetch_add(1, Ordering::SeqCst);
    HASH.with(|h| h.borrow_mut().clear());
}

/// Runs an item (or one of its actions).
pub fn run(item: &Item, action: &str) {
    let target = |p: &str| -> String {
        if p.to_lowercase().ends_with(".lnk") {
            crate::apps::shortcut_target(p).filter(|t| Path::new(t).exists()).unwrap_or_else(|| p.to_string())
        } else {
            p.to_string()
        }
    };
    match (&item.kind, action) {
        (Kind::App, "run") => {
            match item.path.strip_prefix("UWP::") {
                Some(aumid) => shell_exec("open", &format!("shell:AppsFolder\\{aumid}"), ""),
                None => shell_exec("open", &item.path, ""),
            }
            record(&item.title, &item.path);
        }
        (Kind::App, "run_as_admin") => {
            shell_exec("runas", &item.path, "");
            record(&item.title, &item.path);
        }
        (Kind::App, "run_as_diff_user") => shell_exec("runasuser", &item.path, ""),
        (Kind::App, "open_file_location") => reveal(&target(&item.path)),
        (Kind::App | Kind::File, "copy_path") => crate::win::set_clipboard(&target(&item.path)),
        (Kind::App, "copy_app_id") => crate::win::set_clipboard(item.path.strip_prefix("UWP::").unwrap_or(&item.path)),
        (Kind::App, "remove_from_recent") => {
            let mut r = recent();
            r.remove(&format!("{}::{}", item.title, item.path));
            let _ = std::fs::write(recent_path(), serde_json::to_string_pretty(&serde_json::Value::Object(r)).unwrap_or_default());
        }
        (Kind::App, "uninstall") => shell_exec("open", "ms-settings:appsfeatures", ""),
        (Kind::File, "run") => shell_exec("open", &item.path, ""),
        (Kind::File, "reveal_in_explorer") => reveal(&item.path),
        (Kind::Calc(v), _) => crate::win::set_clipboard(v),
        (Kind::System(id), _) => crate::user::run(id),
        (Kind::Web(url), _) => shell_exec("open", url, ""),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn maths() {
        assert_eq!(super::calc("2+2*3"), Some(8.0));
        assert_eq!(super::calc("sqrt(144)"), Some(12.0));
        assert_eq!(super::calc("15% of 200"), Some(30.0));
        assert_eq!(super::calc("2**10"), Some(1024.0));
        assert_eq!(super::calc("-(3)"), Some(-3.0));
        assert_eq!(super::calc("7//2"), Some(3.0));
        assert!(super::calc("2+").is_none());
    }

    #[test]
    fn fuzzy_tiers() {
        let a = super::make_app("WindowsTerminal".into(), "x".into());
        assert_eq!(a.initials, "wt");
        assert_eq!(super::fuzzy("wt", &a), Some(6));
        assert_eq!(super::fuzzy("win", &a), Some(4));
        assert_eq!(super::fuzzy("term", &a), Some(3));
        assert_eq!(super::fuzzy("wtl", &a), Some(1));
    }
}
