// The Wi-Fi half of the network panel: nearby networks, connecting and disconnecting, through the native WLAN API
// (wlanapi.dll). One worker thread owns the WLAN handle and serves commands and WLAN notifications from a single
// channel; the UI reads snapshots. Passwords only pass through here on their way into a new profile: they are never
// logged, stored elsewhere or read back (no WlanGetProfile).

use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::{BOOL, HANDLE};
use windows::Win32::NetworkManagement::WiFi::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Ap {
    pub ssid: String,
    /// The raw SSID bytes (an SSID need not be UTF-8)
    raw: Vec<u8>,
    /// 0..=100
    pub signal: u32,
    pub secure: bool,
    /// Windows has a profile for it: connecting needs no password
    pub saved: bool,
    profile: String,
    pub connected: bool,
    auth: i32,
    cipher: i32,
}

impl Ap {
    /// Connecting to it means asking for a password first.
    pub fn needs_password(&self) -> bool {
        !self.saved && self.secure
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wifi {
    /// A Wi-Fi interface exists
    pub present: bool,
    pub networks: Vec<Ap>,
    pub scanning: bool,
    /// The SSID being connected to (or disconnected from)
    pub pending: Option<String>,
    /// (SSID, short message) of the last attempt that failed
    pub error: Option<(String, String)>,
}

enum Ev {
    Scan,
    Connect(String, Option<String>),
    Disconnect,
    ScanDone,
    /// (SSID bytes, WLAN reason code; 0 = connected)
    Connection(Vec<u8>, u32),
    /// Something changed outside us (another network joined, the link dropped)
    Changed,
}

const ERROR_SHOWN_MS: u64 = 6000;

fn state() -> &'static Mutex<(Wifi, Option<Instant>)> {
    static S: OnceLock<Mutex<(Wifi, Option<Instant>)>> = OnceLock::new();
    S.get_or_init(|| Mutex::new((Wifi::default(), None)))
}

/// The worker's inbox; the worker starts with the first command.
fn inbox() -> &'static Mutex<Sender<Ev>> {
    static T: OnceLock<Mutex<Sender<Ev>>> = OnceLock::new();
    T.get_or_init(|| {
        let (tx, rx) = channel();
        std::thread::spawn(move || worker(rx));
        Mutex::new(tx)
    })
}

fn send(ev: Ev) {
    let _ = inbox().lock().unwrap().send(ev);
}

pub fn get() -> Wifi {
    let mut s = state().lock().unwrap();
    if s.1.is_some_and(|t| t.elapsed() > Duration::from_millis(ERROR_SHOWN_MS)) {
        s.0.error = None;
        s.1 = None;
    }
    s.0.clone()
}

fn publish(f: impl FnOnce(&mut Wifi)) {
    let mut s = state().lock().unwrap();
    let before = s.0.clone();
    f(&mut s.0);
    if s.0.error.is_some() && before.error != s.0.error {
        s.1 = Some(Instant::now());
    }
    if s.0 != before {
        crate::host::notify();
    }
}

/// Lists what Windows already knows at once, then asks the adapter for a fresh scan.
pub fn scan() {
    send(Ev::Scan);
}

/// Connects to a network from the last list; `password` only for a secured network Windows has no profile for.
pub fn connect(ssid: &str, password: Option<String>) {
    if crate::network::dry_run() {
        return;
    }
    send(Ev::Connect(ssid.to_string(), password));
}

pub fn disconnect() {
    if crate::network::dry_run() {
        return;
    }
    send(Ev::Disconnect);
}

/// WLAN notifications arrive on a system thread: forward the few we care about to the worker.
unsafe extern "system" fn on_notification(data: *mut L2_NOTIFICATION_DATA, _ctx: *mut core::ffi::c_void) {
    let Some(d) = data.as_ref() else { return };
    if d.NotificationSource != WLAN_NOTIFICATION_SOURCE_ACM {
        return;
    }
    let code = WLAN_NOTIFICATION_ACM(d.NotificationCode as i32);
    let ev = if code == wlan_notification_acm_scan_complete || code == wlan_notification_acm_scan_fail {
        Ev::ScanDone
    } else if code == wlan_notification_acm_connection_complete || code == wlan_notification_acm_connection_attempt_fail {
        // the notification's profile XML is never looked at: only the SSID and the reason
        match (d.pData as *const WLAN_CONNECTION_NOTIFICATION_DATA).as_ref() {
            Some(c) if d.dwDataSize as usize >= std::mem::size_of::<WLAN_CONNECTION_NOTIFICATION_DATA>() - 2 => {
                let n = (c.dot11Ssid.uSSIDLength as usize).min(32);
                let reason = if code == wlan_notification_acm_connection_attempt_fail && c.wlanReasonCode == 0 { u32::MAX } else { c.wlanReasonCode };
                Ev::Connection(c.dot11Ssid.ucSSID[..n].to_vec(), reason)
            }
            _ => Ev::Changed,
        }
    } else if code == wlan_notification_acm_disconnected || code == wlan_notification_acm_scan_list_refresh {
        Ev::Changed
    } else {
        return;
    };
    send(ev);
}

struct Wlan {
    handle: HANDLE,
    iface: GUID,
}

impl Wlan {
    unsafe fn open() -> Option<Wlan> {
        let mut version = 0u32;
        let mut handle = HANDLE::default();
        if WlanOpenHandle(2, None, &mut version, &mut handle) != 0 {
            return None;
        }
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        let mut iface = None;
        if WlanEnumInterfaces(handle, None, &mut list) == 0 && !list.is_null() {
            let n = (*list).dwNumberOfItems as usize;
            let items = std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), n);
            // the first interface that is up; else the first one
            iface = items.iter().find(|i| i.isState != wlan_interface_state_not_ready).or(items.first()).map(|i| i.InterfaceGuid);
            WlanFreeMemory(list as *const _);
        }
        let Some(iface) = iface else {
            WlanCloseHandle(handle, None);
            return None;
        };
        WlanRegisterNotification(handle, WLAN_NOTIFICATION_SOURCE_ACM, BOOL(1), Some(on_notification), None, None, None);
        Some(Wlan { handle, iface })
    }

    unsafe fn networks(&self) -> Vec<Ap> {
        let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
        if WlanGetAvailableNetworkList(self.handle, &self.iface, 0, None, &mut list) != 0 || list.is_null() {
            return Vec::new();
        }
        let n = (*list).dwNumberOfItems as usize;
        let items = std::slice::from_raw_parts((*list).Network.as_ptr(), n);
        let found = items
            .iter()
            .filter(|a| a.dot11BssType == dot11_BSS_type_infrastructure)
            .map(|a| {
                let len = (a.dot11Ssid.uSSIDLength as usize).min(32);
                let raw = a.dot11Ssid.ucSSID[..len].to_vec();
                let pn = a.strProfileName.iter().position(|&c| c == 0).unwrap_or(0);
                Ap {
                    ssid: String::from_utf8_lossy(&raw).into_owned(),
                    raw,
                    signal: a.wlanSignalQuality.min(100),
                    secure: a.bSecurityEnabled.as_bool(),
                    saved: a.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0,
                    profile: String::from_utf16_lossy(&a.strProfileName[..pn]),
                    connected: a.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                    auth: a.dot11DefaultAuthAlgorithm.0,
                    cipher: a.dot11DefaultCipherAlgorithm.0,
                }
            })
            .collect();
        WlanFreeMemory(list as *const _);
        merge(found)
    }

    unsafe fn connect_profile(&self, profile: &str, raw: &[u8]) -> bool {
        let name: Vec<u16> = profile.encode_utf16().chain(Some(0)).collect();
        let mut ssid = DOT11_SSID { uSSIDLength: raw.len() as u32, ..Default::default() };
        ssid.ucSSID[..raw.len()].copy_from_slice(raw);
        let params = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: PCWSTR(name.as_ptr()),
            pDot11Ssid: &mut ssid,
            pDesiredBssidList: std::ptr::null_mut(),
            dot11BssType: dot11_BSS_type_infrastructure,
            dwFlags: 0,
        };
        WlanConnect(self.handle, &self.iface, &params, None) == 0
    }

    /// Writes a new per-user profile; false if Windows refused it.
    unsafe fn set_profile(&self, xml: &str) -> bool {
        let mut w: Vec<u16> = xml.encode_utf16().chain(Some(0)).collect();
        let mut reason = 0u32;
        let ok = WlanSetProfile(self.handle, &self.iface, 0, PCWSTR(w.as_ptr()), PCWSTR::null(), BOOL(1), None, &mut reason) == 0;
        // the XML may hold the key: wipe our copy
        w.fill(0);
        ok
    }

    unsafe fn delete_profile(&self, name: &str) {
        let w: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        WlanDeleteProfile(self.handle, &self.iface, PCWSTR(w.as_ptr()), None);
    }
}

/// One entry per SSID: hidden ones dropped, duplicates (one per profile, one without) merged, connected first, then
/// by signal.
fn merge(found: Vec<Ap>) -> Vec<Ap> {
    let mut out: Vec<Ap> = Vec::new();
    for a in found {
        if a.raw.is_empty() || a.raw.iter().all(|&b| b == 0) {
            continue;
        }
        match out.iter_mut().find(|o| o.raw == a.raw) {
            Some(o) => {
                // the strongest reading wins; a profile or a connection on either entry counts
                if a.signal > o.signal {
                    o.signal = a.signal;
                }
                if a.saved && !o.saved {
                    o.saved = true;
                    o.profile = a.profile.clone();
                }
                if a.connected {
                    o.connected = true;
                    if a.saved {
                        o.profile = a.profile.clone();
                    }
                }
            }
            None => out.push(a),
        }
    }
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then(b.signal.cmp(&a.signal)).then(a.ssid.to_lowercase().cmp(&b.ssid.to_lowercase())));
    out
}

fn xml_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c => o.push(c),
        }
    }
    o
}

/// The profile's (authentication, encryption) for a network, or None for what only Settings can set up (enterprise,
/// WEP).
fn security(a: &Ap) -> Option<(&'static str, &'static str)> {
    let enc = if a.cipher == DOT11_CIPHER_ALGO_TKIP.0 { "TKIP" } else { "AES" };
    match DOT11_AUTH_ALGORITHM(a.auth) {
        _ if !a.secure => Some(("open", "none")),
        DOT11_AUTH_ALGO_RSNA_PSK => Some(("WPA2PSK", enc)),
        DOT11_AUTH_ALGO_WPA_PSK => Some(("WPAPSK", enc)),
        DOT11_AUTH_ALGO_WPA3_SAE => Some(("WPA3SAE", "AES")),
        DOT11_AUTH_ALGO_OWE => Some(("OWE", "AES")),
        _ => None,
    }
}

/// A WLAN profile for a network Windows doesn't know yet (key: the passphrase, for a PSK/SAE network).
fn profile_xml(a: &Ap, key: Option<&str>) -> Option<String> {
    let (auth, enc) = security(a)?;
    let name = xml_escape(&a.ssid);
    let hex: String = a.raw.iter().map(|b| format!("{b:02X}")).collect();
    let shared = match key {
        Some(k) if auth != "open" && auth != "OWE" => format!(
            "<sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>",
            xml_escape(k)
        ),
        _ => String::new(),
    };
    Some(format!(
        "<?xml version=\"1.0\"?>\
<WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\">\
<name>{name}</name>\
<SSIDConfig><SSID><hex>{hex}</hex><name>{name}</name></SSID></SSIDConfig>\
<connectionType>ESS</connectionType><connectionMode>auto</connectionMode>\
<MSM><security><authEncryption><authentication>{auth}</authentication><encryption>{enc}</encryption><useOneX>false</useOneX></authEncryption>{shared}</security></MSM>\
</WLANProfile>"
    ))
}

/// A passphrase Windows would accept: 8-63 characters, or 64 hex digits.
pub fn valid_passphrase(k: &str) -> bool {
    let n = k.chars().count();
    (8..=63).contains(&n) || (n == 64 && k.chars().all(|c| c.is_ascii_hexdigit()))
}

/// What a failed attempt tells the user.
fn failure(reason: u32, new_key: bool) -> String {
    // MSMSEC (the security module) reasons on a network we just gave a key: almost always that key
    let msmsec = (0x40000..0x50000).contains(&reason);
    if reason == WLAN_REASON_CODE_MSMSEC_PSK_MISMATCH_SUSPECTED || reason == WLAN_REASON_CODE_KEY_MISMATCH || (new_key && msmsec) {
        "Wrong password?".into()
    } else {
        "Couldn't connect".into()
    }
}

struct Attempt {
    raw: Vec<u8>,
    ssid: String,
    /// The profile we wrote for it, removed again if the attempt fails (so a wrong key isn't remembered)
    created: Option<String>,
    has_key: bool,
    until: Instant,
}

fn worker(rx: Receiver<Ev>) {
    let Some(wlan) = (unsafe { Wlan::open() }) else {
        publish(|w| w.present = false);
        // keep draining, so senders never block on a dead worker
        while rx.recv().is_ok() {}
        return;
    };
    publish(|w| w.present = true);
    let reread = |wlan: &Wlan| {
        let list = unsafe { wlan.networks() };
        publish(|w| w.networks = list);
    };
    let mut scan_until: Option<Instant> = None;
    let mut attempt: Option<Attempt> = None;
    loop {
        let wait = [scan_until, attempt.as_ref().map(|a| a.until)].into_iter().flatten().min().map(|t| t.saturating_duration_since(Instant::now())).unwrap_or(Duration::from_secs(3600));
        let ev = match rx.recv_timeout(wait) {
            Ok(ev) => Some(ev),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let now = Instant::now();
        match ev {
            Some(Ev::Scan) => {
                reread(&wlan);
                if unsafe { WlanScan(wlan.handle, &wlan.iface, None, None, None) } == 0 {
                    // the adapter answers within ~4 s; don't wait forever if the notification is lost
                    scan_until = Some(now + Duration::from_secs(5));
                    publish(|w| w.scanning = true);
                }
            }
            Some(Ev::ScanDone) => {
                if scan_until.take().is_some() {
                    publish(|w| w.scanning = false);
                }
                reread(&wlan);
            }
            Some(Ev::Changed) => reread(&wlan),
            Some(Ev::Connect(ssid, key)) => {
                if attempt.is_some() {
                    continue;
                }
                let networks = get().networks;
                let Some(ap) = networks.into_iter().find(|a| a.ssid == ssid) else { continue };
                publish(|w| {
                    w.pending = Some(ssid.clone());
                    w.error = None;
                });
                let mut created = None;
                let started = unsafe {
                    if ap.saved {
                        wlan.connect_profile(&ap.profile, &ap.raw)
                    } else {
                        let mut xml = profile_xml(&ap, key.as_deref());
                        let ok = match xml.as_deref() {
                            Some(x) if wlan.set_profile(x) => {
                                created = Some(ap.ssid.clone());
                                wlan.connect_profile(&ap.ssid, &ap.raw)
                            }
                            _ => false,
                        };
                        // the XML carries the key: wipe it before letting go
                        if let Some(x) = xml.as_mut() {
                            x.as_mut_vec().fill(b' ');
                        }
                        ok
                    }
                };
                if let Some(mut k) = key {
                    unsafe { k.as_mut_vec().fill(b' ') };
                }
                if started {
                    attempt = Some(Attempt { raw: ap.raw, ssid, created, has_key: !ap.saved && ap.secure, until: now + Duration::from_secs(30) });
                } else {
                    if let Some(p) = created {
                        unsafe { wlan.delete_profile(&p) };
                    }
                    let msg = if security(&ap).is_none() { "Connect to it in Settings" } else { "Couldn't connect" };
                    publish(|w| {
                        w.pending = None;
                        w.error = Some((ssid, msg.into()));
                    });
                }
            }
            Some(Ev::Connection(raw, reason)) => {
                if attempt.as_ref().is_some_and(|a| a.raw == raw) {
                    let a = attempt.take().unwrap();
                    finish(&wlan, a, reason);
                }
                reread(&wlan);
            }
            Some(Ev::Disconnect) => {
                let current = get().networks.into_iter().find(|a| a.connected).map(|a| a.ssid);
                if attempt.is_some() || current.is_none() {
                    continue;
                }
                publish(|w| {
                    w.pending = current.clone();
                    w.error = None;
                });
                unsafe { WlanDisconnect(wlan.handle, &wlan.iface, None) };
                // the disconnected notification re-reads the list; the pending mark goes now
                std::thread::sleep(Duration::from_millis(300));
                publish(|w| w.pending = None);
                reread(&wlan);
            }
            None => {}
        }
        // timeouts
        if scan_until.is_some_and(|t| now >= t) {
            scan_until = None;
            publish(|w| w.scanning = false);
            reread(&wlan);
        }
        if attempt.as_ref().is_some_and(|a| Instant::now() >= a.until) {
            let a = attempt.take().unwrap();
            finish(&wlan, a, u32::MAX);
            reread(&wlan);
        }
    }
}

fn finish(wlan: &Wlan, a: Attempt, reason: u32) {
    if reason == WLAN_REASON_CODE_SUCCESS {
        publish(|w| w.pending = None);
        return;
    }
    if let Some(p) = &a.created {
        unsafe { wlan.delete_profile(p) };
    }
    let msg = failure(reason, a.has_key);
    publish(|w| {
        w.pending = None;
        w.error = Some((a.ssid, msg));
    });
}

/// Signal quality (0-100) as Material Symbols' Wi-Fi bars.
pub fn signal_glyph(q: u32) -> u32 {
    match q {
        0..=19 => 0xf0b0,  // signal_wifi_0_bar
        20..=39 => 0xebe4, // network_wifi_1_bar
        40..=59 => 0xebd6, // network_wifi_2_bar
        60..=79 => 0xebe1, // network_wifi_3_bar
        _ => 0xe1d8,       // signal_wifi_4_bar
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ap(ssid: &str, signal: u32, saved: bool, connected: bool) -> Ap {
        Ap { ssid: ssid.into(), raw: ssid.as_bytes().to_vec(), signal, secure: true, saved, profile: if saved { ssid.into() } else { String::new() }, connected, auth: 7, cipher: 4 }
    }

    #[test]
    fn merges_and_sorts() {
        let list = merge(vec![ap("b", 40, false, false), ap("a", 90, false, false), ap("b", 70, true, false), ap("c", 10, true, true), ap("", 99, false, false)]);
        let names: Vec<&str> = list.iter().map(|a| a.ssid.as_str()).collect();
        assert_eq!(names, ["c", "a", "b"]);
        assert_eq!(list[2].signal, 70);
        assert!(list[2].saved);
    }

    #[test]
    fn profile_escapes() {
        let mut a = ap("A&B <x>", 50, false, false);
        let x = profile_xml(&a, Some("p\"w<d>&")).unwrap();
        assert!(x.contains("<name>A&amp;B &lt;x&gt;</name>"));
        assert!(x.contains("<keyMaterial>p&quot;w&lt;d&gt;&amp;</keyMaterial>"));
        assert!(x.contains("<authentication>WPA2PSK</authentication><encryption>AES</encryption>"));
        assert!(x.contains("<hex>412642203C783E</hex>"));
        a.auth = 9;
        assert!(profile_xml(&a, Some("12345678")).unwrap().contains("WPA3SAE"));
        a.auth = 6; // enterprise
        assert!(profile_xml(&a, Some("12345678")).is_none());
        a.secure = false;
        assert!(!profile_xml(&a, None).unwrap().contains("sharedKey"));
    }

    #[test]
    fn passphrases() {
        assert!(!valid_passphrase("short"));
        assert!(valid_passphrase("longenough"));
        assert!(valid_passphrase(&"a".repeat(64)));
        assert!(!valid_passphrase(&"z".repeat(64)));
    }
}
