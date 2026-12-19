// YASB's NotificationCenter and DoNotDisturb: Windows' notification list (UserNotificationListener), enriched from
// each app's toast history XML (attribution, logo, hero and inline images, launch arguments), and the Focus Assist
// profile (IQuietHoursSettings). A worker re-reads the list every 2 s; YASB watches WNF counters instead.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use windows::core::{interface, Interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, ToastNotificationManager};
use windows::Win32::System::Com::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub attribution: String,
    /// ms since 1970
    pub time: i64,
    pub logo: String,
    pub logo_circle: bool,
    pub hero: String,
    pub image: String,
    pub launch: String,
    pub activation: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Center {
    pub allowed: bool,
    pub notes: Vec<Note>,
    /// Do Not Disturb: disabled, priority, alarms or unknown
    pub dnd: String,
}

impl Default for Center {
    fn default() -> Center {
        Center { allowed: true, notes: Vec::new(), dnd: "unknown".into() }
    }
}

struct Shared {
    center: Mutex<Center>,
    kick: Mutex<bool>,
    wake: std::sync::Condvar,
}

fn shared() -> &'static Arc<Shared> {
    static S: OnceLock<Arc<Shared>> = OnceLock::new();
    S.get_or_init(|| {
        let s = Arc::new(Shared { center: Mutex::new(Center::default()), kick: Mutex::new(false), wake: Default::default() });
        let w = s.clone();
        std::thread::spawn(move || worker(w));
        s
    })
}

pub fn get() -> Center {
    shared().center.lock().unwrap().clone()
}

/// Re-read now (on every panel open, and after changes).
pub fn refresh() {
    let s = shared();
    *s.kick.lock().unwrap() = true;
    s.wake.notify_one();
}

fn worker(s: Arc<Shared>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let listener = UserNotificationListener::Current().ok();
    let allowed = listener
        .as_ref()
        .and_then(|l| l.RequestAccessAsync().ok())
        .and_then(|op| op.get().ok())
        .is_some_and(|st| st == UserNotificationListenerAccessStatus::Allowed);
    loop {
        let notes = match (&listener, allowed) {
            (Some(l), true) => read(l).unwrap_or_else(|| s.center.lock().unwrap().notes.clone()),
            _ => Vec::new(),
        };
        let c = Center { allowed, notes, dnd: dnd() };
        {
            let mut cur = s.center.lock().unwrap();
            if *cur != c {
                *cur = c;
                crate::host::notify();
            }
        }
        let mut k = s.kick.lock().unwrap();
        if !*k {
            k = s.wake.wait_timeout(k, Duration::from_secs(2)).unwrap().0;
        }
        *k = false;
    }
}

fn ms(dt: windows::Foundation::DateTime) -> i64 {
    (dt.UniversalTime - 116_444_736_000_000_000) / 10_000
}

/// The toast XML Windows keeps for an app, newest last.
fn history(aumid: &str) -> Vec<XmlDocument> {
    let Ok(h) = ToastNotificationManager::History() else { return Vec::new() };
    let Ok(list) = h.GetHistoryWithId(&HSTRING::from(aumid)) else { return Vec::new() };
    list.into_iter().filter_map(|t| t.Content().ok()).collect()
}

fn attr(e: &windows::Data::Xml::Dom::IXmlNode, name: &str) -> String {
    e.Attributes()
        .ok()
        .and_then(|a| a.GetNamedItem(&HSTRING::from(name)).ok())
        .and_then(|n| n.InnerText().ok())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn texts(doc: &XmlDocument) -> (Vec<String>, String) {
    let mut plain = Vec::new();
    let mut attribution = String::new();
    if let Ok(nodes) = doc.GetElementsByTagName(&HSTRING::from("text")) {
        for n in nodes {
            let t = n.InnerText().map(|s| s.to_string()).unwrap_or_default();
            if attr(&n, "placement") == "attribution" {
                attribution = t;
            } else {
                plain.push(t);
            }
        }
    }
    (plain, attribution)
}

/// A toast image's src as a file path, or "".
fn resolve(src: &str, family: &str, installed: &str) -> String {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let path = if let Some(p) = src.strip_prefix("file:///") {
        p.replace('/', "\\")
    } else if let Some(p) = src.strip_prefix("ms-appx:///") {
        if installed.is_empty() {
            return String::new();
        }
        format!("{installed}\\{}", p.replace('/', "\\"))
    } else if let Some(p) = src.strip_prefix("ms-appdata:///local/") {
        format!("{local}\\Packages\\{family}\\LocalState\\{}", p.replace('/', "\\"))
    } else if src.starts_with("http://") || src.starts_with("https://") {
        downloaded(src).unwrap_or_default()
    } else {
        src.to_string()
    };
    let path = percent_decode(&path);
    if std::path::Path::new(&path).is_file() {
        path
    } else {
        String::new()
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Where Windows saved a web image it downloaded for a toast.
fn downloaded(url: &str) -> Option<String> {
    use windows::Win32::System::Registry::*;
    unsafe {
        let base: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\PushNotifications\wpnidm".encode_utf16().chain(Some(0)).collect();
        let mut key = HKEY::default();
        RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(base.as_ptr()), 0, KEY_READ, &mut key).ok().ok()?;
        let read = |k: HKEY, name: &str| -> Option<String> {
            let n: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            let mut buf = [0u16; 2048];
            let mut len = (buf.len() * 2) as u32;
            RegGetValueW(k, PCWSTR::null(), PCWSTR(n.as_ptr()), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len)).ok().ok()?;
            let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
            Some(String::from_utf16_lossy(&buf[..end]))
        };
        let mut found = None;
        let mut i = 0;
        loop {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(key, i, PWSTR(name.as_mut_ptr()), &mut len, None, PWSTR::null(), None, None).is_err() {
                break;
            }
            i += 1;
            let mut sub = HKEY::default();
            if RegOpenKeyExW(key, PCWSTR(name.as_ptr()), 0, KEY_READ, &mut sub).is_ok() {
                if read(sub, "Url").as_deref() == Some(url) {
                    found = read(sub, "LocalPath");
                }
                let _ = RegCloseKey(sub);
            }
            if found.is_some() {
                break;
            }
        }
        let _ = RegCloseKey(key);
        found
    }
}

fn read(l: &UserNotificationListener) -> Option<Vec<Note>> {
    let list = l.GetNotificationsAsync(NotificationKinds::Toast).ok()?.get().ok()?;
    let mut notes = Vec::new();
    let mut histories: Vec<(String, Vec<(XmlDocument, bool)>)> = Vec::new();
    for n in list {
        let id = n.Id().unwrap_or(0);
        let info = n.AppInfo().ok();
        let app_id = info.as_ref().and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default();
        let app_name = info.as_ref().and_then(|i| i.DisplayInfo().ok()).and_then(|d| d.DisplayName().ok()).map(|s| s.to_string()).unwrap_or_default();
        let package = info.as_ref().and_then(|i| i.Package().ok());
        let family = info.as_ref().and_then(|i| i.PackageFamilyName().ok()).map(|s| s.to_string()).unwrap_or_default();
        let installed = package.and_then(|p| p.InstalledLocation().ok()).and_then(|f| f.Path().ok()).map(|s| s.to_string()).unwrap_or_default();
        let mut texts_of = Vec::new();
        if let Ok(b) = n.Notification().and_then(|x| x.Visual()).and_then(|v| v.GetBinding(&KnownNotificationBindings::ToastGeneric()?)) {
            if let Ok(els) = b.GetTextElements() {
                texts_of = els.into_iter().filter_map(|t| t.Text().ok()).map(|s| s.to_string()).collect();
            }
        }
        let mut note = Note {
            id,
            app_name,
            title: texts_of.first().cloned().unwrap_or_default(),
            body: texts_of.iter().skip(1).cloned().collect::<Vec<_>>().join("\n"),
            time: n.CreationTime().map(ms).unwrap_or(0),
            ..Default::default()
        };
        // the matching toast in the app's history: its texts begin with the listener's
        if !app_id.is_empty() {
            if !histories.iter().any(|h| h.0 == app_id) {
                histories.push((app_id.clone(), history(&app_id).into_iter().map(|d| (d, false)).collect()));
            }
            let h = &mut histories.iter_mut().find(|h| h.0 == app_id).unwrap().1;
            let found = h.iter_mut().rev().find(|(d, used)| !used && texts(d).0.iter().take(texts_of.len()).eq(texts_of.iter()));
            if let Some((doc, used)) = found {
                *used = true;
                note.attribution = texts(doc).1;
                if let Ok(toast) = doc.GetElementsByTagName(&HSTRING::from("toast")).and_then(|l| l.Item(0)) {
                    note.launch = attr(&toast, "launch");
                    note.activation = attr(&toast, "activationType");
                    let stamp = attr(&toast, "displayTimestamp");
                    if let Some(t) = parse_iso(&stamp) {
                        note.time = t;
                    }
                }
                if let Ok(images) = doc.GetElementsByTagName(&HSTRING::from("image")) {
                    for img in images {
                        let src = resolve(&attr(&img, "src"), &family, &installed);
                        match attr(&img, "placement").as_str() {
                            "appLogoOverride" => {
                                note.logo = src;
                                note.logo_circle = attr(&img, "hint-crop") == "circle";
                            }
                            "hero" => note.hero = src,
                            "" if note.image.is_empty() => note.image = src,
                            _ => {}
                        }
                    }
                }
            }
        }
        note.app_id = app_id;
        notes.push(note);
    }
    notes.sort_by(|a, b| b.time.cmp(&a.time).then(b.id.cmp(&a.id)));
    Some(notes)
}

/// "2026-12-19T10:00:00Z" (or with an offset) to ms since 1970.
fn parse_iso(s: &str) -> Option<i64> {
    if s.len() < 19 {
        return None;
    }
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    // days from civil (Howard Hinnant)
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let mut t = ((days * 24 + h) * 60 + mi) * 60 + se;
    let rest = &s[19..];
    let rest = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    if let Some(sign) = rest.chars().next().filter(|c| *c == '+' || *c == '-') {
        let oh: i64 = rest.get(1..3)?.parse().ok()?;
        let om: i64 = rest.get(4..6).and_then(|x| x.parse().ok()).unwrap_or(0);
        let off = (oh * 60 + om) * 60;
        t -= if sign == '+' { off } else { -off };
    }
    Some(t * 1000)
}

fn listener() -> Option<UserNotificationListener> {
    UserNotificationListener::Current().ok()
}

pub fn dismiss(id: u32) {
    std::thread::spawn(move || {
        if let Some(l) = listener() {
            let _ = l.RemoveNotification(id);
        }
        refresh();
    });
}

pub fn clear_app(app_id: String) {
    let ids: Vec<u32> = get().notes.iter().filter(|n| n.app_id == app_id).map(|n| n.id).collect();
    std::thread::spawn(move || {
        if let Ok(h) = ToastNotificationManager::History() {
            let _ = h.ClearWithId(&HSTRING::from(&app_id));
        }
        if let Some(l) = listener() {
            for id in ids {
                let _ = l.RemoveNotification(id);
            }
        }
        refresh();
    });
}

pub fn clear_all() {
    let apps: Vec<String> = get().notes.iter().map(|n| n.app_id.clone()).collect();
    std::thread::spawn(move || {
        if let Ok(h) = ToastNotificationManager::History() {
            for a in &apps {
                let _ = h.ClearWithId(&HSTRING::from(a));
            }
        }
        if let Some(l) = listener() {
            let _ = l.ClearNotifications();
        }
        refresh();
    });
}

pub fn open_center() {
    crate::apps::open("ms-actioncenter:", "");
}

#[interface("53E31837-6600-4A81-9395-75CFFE746F94")]
unsafe trait INotificationActivationCallback: IUnknown {
    fn Activate(&self, app: PCWSTR, args: PCWSTR, data: *const u8, count: u32) -> HRESULT;
}

/// The COM class an app registered to receive its toasts' clicks.
fn activator(aumid: &str) -> Option<GUID> {
    use windows::Win32::System::Registry::*;
    let key: Vec<u16> = format!("AppUserModelId\\{aumid}").encode_utf16().chain(Some(0)).collect();
    let name: Vec<u16> = "CustomActivator".encode_utf16().chain(Some(0)).collect();
    let mut buf = [0u16; 64];
    let mut len = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(HKEY_CLASSES_ROOT, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len)).ok().ok()?;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
    let s = String::from_utf16_lossy(&buf[..end]);
    let hex: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    u128::from_str_radix(&hex, 16).ok().map(GUID::from_u128)
}

/// What clicking a notification does: its protocol link, its app's activator, or just the app.
pub fn activate(note: &Note) {
    let note = note.clone();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let protocol = note.activation == "protocol" || (note.launch.contains(':') && !note.launch.contains(' ') && note.activation.is_empty() && note.launch.split(':').next().is_some_and(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))));
        if protocol && !note.launch.is_empty() {
            crate::apps::open(&note.launch, "");
            return;
        }
        let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(windows::Win32::UI::WindowsAndMessaging::ASFW_ANY);
        if let Some(clsid) = activator(&note.app_id) {
            if let Ok(cb) = CoCreateInstance::<_, IUnknown>(&clsid, None, CLSCTX_LOCAL_SERVER).and_then(|u| u.cast::<INotificationActivationCallback>()) {
                let a: Vec<u16> = note.app_id.encode_utf16().chain(Some(0)).collect();
                let l: Vec<u16> = note.launch.encode_utf16().chain(Some(0)).collect();
                if cb.Activate(PCWSTR(a.as_ptr()), PCWSTR(l.as_ptr()), std::ptr::null(), 0).is_ok() {
                    return;
                }
            }
        }
        crate::apps::open("explorer.exe", &format!("shell:AppsFolder\\{}", note.app_id));
    });
}

// ---------------------------------------------------------------- Do Not Disturb

#[interface("6BFF4732-81EC-4FFB-AE67-B6C1BC29631F")]
unsafe trait IQuietHoursSettings: IUnknown {
    fn get_UserSelectedProfile(&self, id: *mut PWSTR) -> HRESULT;
    fn put_UserSelectedProfile(&self, id: PCWSTR) -> HRESULT;
}
const CLSID_QUIET_HOURS: GUID = GUID::from_u128(0xF53321FA_34F8_4B7F_B9A3_361877CB94CF);

fn quiet_hours() -> Option<IQuietHoursSettings> {
    unsafe { CoCreateInstance::<_, IUnknown>(&CLSID_QUIET_HOURS, None, CLSCTX_LOCAL_SERVER).ok()?.cast().ok() }
}

/// disabled, priority, alarms or unknown.
pub fn dnd() -> String {
    let Some(q) = quiet_hours() else { return "unknown".into() };
    unsafe {
        let mut p = PWSTR::null();
        if q.get_UserSelectedProfile(&mut p).is_err() || p.is_null() {
            return "unknown".into();
        }
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        match s.rsplit('.').next().unwrap_or("") {
            "Unrestricted" => "disabled",
            "PriorityOnly" => "priority",
            "AlarmsOnly" => "alarms",
            _ => "unknown",
        }
        .into()
    }
}

pub fn set_dnd(status: &str) {
    let id = match status {
        "disabled" => "Microsoft.QuietHoursProfile.Unrestricted",
        "priority" => "Microsoft.QuietHoursProfile.PriorityOnly",
        "alarms" => "Microsoft.QuietHoursProfile.AlarmsOnly",
        _ => return,
    };
    if let Some(q) = quiet_hours() {
        let w: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let _ = q.put_UserSelectedProfile(PCWSTR(w.as_ptr()));
        }
    }
    refresh();
}
