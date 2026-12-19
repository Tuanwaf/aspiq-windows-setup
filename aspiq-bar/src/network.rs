// YASB's NetworkConnections + WifiNetworks, and the radio half of BluetoothMonitor: the primary connection
// (NetworkInformation, re-read on NetworkStatusChanged) and the Wi-Fi / Bluetooth radios (Windows.Devices.Radios).
// WinRT calls block, so they run on a worker thread; the UI reads snapshots.

use std::sync::{Arc, Mutex, OnceLock};

use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Networking::Connectivity::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Primary {
    /// wifi, ethernet, mobile, other or none
    pub kind: String,
    pub name: String,
    pub ssid: String,
    pub adapter: String,
    pub ip: String,
    /// none, local, constrained or internet
    pub connectivity: String,
}

impl Default for Primary {
    fn default() -> Primary {
        Primary { kind: "none".into(), name: String::new(), ssid: String::new(), adapter: String::new(), ip: String::new(), connectivity: "none".into() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RadioInfo {
    pub available: bool,
    pub on: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub primary: Primary,
    pub wifi: RadioInfo,
    pub bluetooth: RadioInfo,
    /// A radio is being switched
    pub busy: bool,
}

fn state() -> &'static Arc<Mutex<Net>> {
    static S: OnceLock<Arc<Mutex<Net>>> = OnceLock::new();
    S.get_or_init(|| {
        let s = Arc::new(Mutex::new(Net::default()));
        start(s.clone());
        s
    })
}

pub fn get() -> Net {
    state().lock().unwrap().clone()
}

fn publish(n: impl FnOnce(&mut Net)) {
    let mut s = state().lock().unwrap();
    let before = s.clone();
    n(&mut s);
    if *s != before {
        crate::host::notify();
    }
}

fn adapter_alias(id: windows::core::GUID) -> String {
    use windows::Win32::NetworkManagement::IpHelper::*;
    use windows::Win32::NetworkManagement::Ndis::NET_LUID_LH;
    unsafe {
        let mut luid = NET_LUID_LH::default();
        if ConvertInterfaceGuidToLuid(&id, &mut luid).is_err() {
            return String::new();
        }
        let mut buf = [0u16; 257];
        if ConvertInterfaceLuidToAlias(&luid, &mut buf).is_err() {
            return String::new();
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
        String::from_utf16_lossy(&buf[..n])
    }
}

fn read_primary() -> Primary {
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile().or_else(|_| {
        // fallback: the first connected profile
        NetworkInformation::GetConnectionProfiles()?
            .into_iter()
            .find(|p| p.GetNetworkConnectivityLevel().is_ok_and(|l| l != NetworkConnectivityLevel::None))
            .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))
    }) else {
        return Primary::default();
    };
    let level = profile.GetNetworkConnectivityLevel().unwrap_or(NetworkConnectivityLevel::None);
    let connectivity = match level {
        NetworkConnectivityLevel::InternetAccess => "internet",
        NetworkConnectivityLevel::ConstrainedInternetAccess => "constrained",
        NetworkConnectivityLevel::LocalAccess => "local",
        _ => "none",
    };
    let adapter = profile.NetworkAdapter().ok();
    let adapter_id = adapter.as_ref().and_then(|a| a.NetworkAdapterId().ok());
    let kind = if profile.IsWlanConnectionProfile().unwrap_or(false) {
        "wifi"
    } else if profile.IsWwanConnectionProfile().unwrap_or(false) {
        "mobile"
    } else if adapter.as_ref().and_then(|a| a.IanaInterfaceType().ok()) == Some(6) {
        "ethernet"
    } else {
        "other"
    };
    let ssid = if kind == "wifi" {
        profile.WlanConnectionProfileDetails().and_then(|d| d.GetConnectedSsid()).map(|s| s.to_string()).unwrap_or_default()
    } else {
        String::new()
    };
    let ip = NetworkInformation::GetHostNames()
        .ok()
        .and_then(|names| {
            names.into_iter().find_map(|h| {
                let info = h.IPInformation().ok()?;
                let same = info.NetworkAdapter().ok()?.NetworkAdapterId().ok()? == adapter_id?;
                let v4 = h.Type().ok()? == windows::Networking::HostNameType::Ipv4;
                (same && v4).then(|| h.CanonicalName().ok().map(|s| s.to_string())).flatten()
            })
        })
        .unwrap_or_default();
    Primary {
        kind: kind.into(),
        name: profile.ProfileName().map(|s| s.to_string()).unwrap_or_default(),
        ssid,
        adapter: adapter_id.map(adapter_alias).unwrap_or_default(),
        ip,
        connectivity: connectivity.into(),
    }
}

fn radio(kind: RadioKind) -> Option<Radio> {
    Radio::GetRadiosAsync().ok()?.get().ok()?.into_iter().find(|r| r.Kind().ok() == Some(kind))
}

fn read_radio(kind: RadioKind) -> RadioInfo {
    match radio(kind) {
        Some(r) => RadioInfo { available: true, on: r.State().ok() == Some(RadioState::On) },
        None => RadioInfo::default(),
    }
}

fn start(_s: Arc<Mutex<Net>>) {
    std::thread::spawn(|| {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let reread = || {
            let p = read_primary();
            publish(|n| n.primary = p);
        };
        reread();
        let _ = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
            let p = read_primary();
            publish(|n| n.primary = p);
            Ok(())
        }));
        for (kind, wifi) in [(RadioKind::WiFi, true), (RadioKind::Bluetooth, false)] {
            let info = read_radio(kind);
            publish(|n| if wifi { n.wifi = info } else { n.bluetooth = info });
            if let Some(r) = radio(kind) {
                let _ = r.StateChanged(&windows::Foundation::TypedEventHandler::new(move |r: &Option<Radio>, _| {
                    let on = r.as_ref().and_then(|r| r.State().ok()) == Some(RadioState::On);
                    publish(|n| {
                        let i = RadioInfo { available: true, on };
                        if wifi {
                            n.wifi = i
                        } else {
                            n.bluetooth = i
                        }
                    });
                    Ok(())
                }));
                // the radio object must live for its event to keep firing
                std::mem::forget(r);
            }
        }
        // keep the thread (and its registrations) alive
        loop {
            std::thread::park();
        }
    });
}

/// ASPIQ_DRY_RUN set: actions that change the machine (radios, connections, pairing) do nothing, so --shot runs on a
/// live PC can click through the panels safely.
pub fn dry_run() -> bool {
    std::env::var_os("ASPIQ_DRY_RUN").is_some()
}

/// Turns a radio on or off (Windows may ask for access the first time).
pub fn set_radio(wifi: bool, on: bool) {
    if dry_run() {
        return;
    }
    publish(|n| n.busy = true);
    std::thread::spawn(move || {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let allowed = Radio::RequestAccessAsync().and_then(|a| a.get()).map(|s| s == RadioAccessStatus::Allowed).unwrap_or(false);
        let kind = if wifi { RadioKind::WiFi } else { RadioKind::Bluetooth };
        if allowed {
            if let Some(r) = radio(kind) {
                let _ = r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).and_then(|op| op.get());
            }
        }
        let info = read_radio(kind);
        publish(|n| {
            n.busy = false;
            if wifi {
                n.wifi = info
            } else {
                n.bluetooth = info
            }
        });
    });
}
