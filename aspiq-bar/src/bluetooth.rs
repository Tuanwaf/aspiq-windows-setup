// The device half of YASB's BluetoothMonitor: paired classic and LE devices with their connection state and
// battery, read every 2 s while a panel watches; (dis)connecting classic audio devices through their audio endpoints'
// Kernel Streaming one-shot properties (KSPROPSETID_BtAudio), which is all Windows offers apps.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::System::Com::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub name: String,
    pub address: u64,
    pub connected: bool,
    /// -1 unknown
    pub battery: i32,
    /// A classic audio device: the only kind apps can connect or disconnect
    pub can_connect: bool,
    /// Paired over Bluetooth LE (forgotten through WinRT rather than BluetoothRemoveDevice)
    pub le: bool,
}

/// A nearby device that isn't paired yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Its association endpoint id
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bt {
    pub devices: Vec<Device>,
    pub pending: Option<u64>,
    pub error: String,
    /// Unpaired devices seen while discovery runs (named ones only)
    pub available: Vec<Found>,
    pub discovering: bool,
    /// The found device being paired, and the PIN to compare or type on it (if any)
    pub pairing: Option<String>,
    pub pin: String,
    /// The paired device being forgotten
    pub forgetting: Option<u64>,
}

static WATCHING: AtomicBool = AtomicBool::new(false);
const ERROR_SHOWN_MS: u64 = 4000;

fn state() -> &'static Mutex<(Bt, Option<Instant>)> {
    static S: OnceLock<Mutex<(Bt, Option<Instant>)>> = OnceLock::new();
    S.get_or_init(|| {
        std::thread::spawn(worker);
        Mutex::new((Bt::default(), None))
    })
}

pub fn get() -> Bt {
    let mut s = state().lock().unwrap();
    if s.1.is_some_and(|t| t.elapsed() > Duration::from_millis(ERROR_SHOWN_MS)) {
        s.0.error.clear();
        s.1 = None;
    }
    s.0.clone()
}

fn publish(f: impl FnOnce(&mut Bt)) {
    let mut s = state().lock().unwrap();
    let before = s.0.clone();
    f(&mut s.0);
    if !s.0.error.is_empty() && before.error != s.0.error {
        s.1 = Some(Instant::now());
    }
    if s.0 != before {
        crate::host::notify();
    }
}

/// Devices are only read while someone looks.
pub fn watch(on: bool) {
    WATCHING.store(on, Ordering::SeqCst);
    let _ = state();
}

/// A Bluetooth adapter is present (YASB asks PnP once, at start).
pub fn present() -> bool {
    static P: OnceLock<bool> = OnceLock::new();
    *P.get_or_init(|| unsafe {
        let Ok(set) = SetupDiGetClassDevsW(Some(&GUID_DEVCLASS_BLUETOOTH), PCWSTR::null(), None, DIGCF_PRESENT) else { return false };
        let mut info = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
        let any = SetupDiEnumDeviceInfo(set, 0, &mut info).is_ok();
        let _ = SetupDiDestroyDeviceInfoList(set);
        any
    })
}

fn worker() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    loop {
        if WATCHING.load(Ordering::SeqCst) {
            let list = read_devices();
            publish(|b| b.devices = list);
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(100));
                if !WATCHING.load(Ordering::SeqCst) {
                    break;
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

fn mac(a: u64) -> String {
    format!("{:012X}", a & 0xFFFF_FFFF_FFFF)
}

/// Battery percentages by MAC, from the Bluetooth PnP nodes (prefers the hands-free node).
fn batteries() -> Vec<(String, i32)> {
    const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5), pid: 2 };
    let mut out: Vec<(String, i32)> = Vec::new();
    unsafe {
        for enumerator in ["BthHFEnum", "BTHENUM", "BTHLE"] {
            let e: Vec<u16> = enumerator.encode_utf16().chain(Some(0)).collect();
            let Ok(set) = SetupDiGetClassDevsW(None, PCWSTR(e.as_ptr()), None, DIGCF_PRESENT | DIGCF_ALLCLASSES) else { continue };
            let mut i = 0;
            loop {
                let mut info = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
                if SetupDiEnumDeviceInfo(set, i, &mut info).is_err() {
                    break;
                }
                i += 1;
                let mut id = [0u16; 512];
                if SetupDiGetDeviceInstanceIdW(set, &info, Some(&mut id), None).is_err() {
                    continue;
                }
                let n = id.iter().position(|&c| c == 0).unwrap_or(0);
                let id = String::from_utf16_lossy(&id[..n]).to_uppercase();
                let mut ty = DEVPROPTYPE::default();
                let mut v = [0u8; 4];
                if SetupDiGetDevicePropertyW(set, &info, &DEVPKEY_BLUETOOTH_BATTERY, &mut ty, Some(&mut v), None, 0).is_ok() {
                    out.push((id, v[0] as i32));
                }
            }
            let _ = SetupDiDestroyDeviceInfoList(set);
        }
    }
    out
}

fn read_devices() -> Vec<Device> {
    let mut list: Vec<Device> = Vec::new();
    let batteries = batteries();
    let battery = |a: u64| batteries.iter().find(|(id, _)| id.contains(&mac(a))).map(|b| b.1).unwrap_or(-1);
    unsafe {
        let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: TRUE,
            fReturnRemembered: TRUE,
            fReturnConnected: TRUE,
            fReturnUnknown: FALSE,
            fIssueInquiry: FALSE,
            cTimeoutMultiplier: 0,
            hRadio: HANDLE::default(),
        };
        let mut info = BLUETOOTH_DEVICE_INFO { dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
        if let Ok(find) = BluetoothFindFirstDevice(&params, &mut info) {
            loop {
                let n = info.szName.iter().position(|&c| c == 0).unwrap_or(0);
                let address = info.Address.Anonymous.ullLong;
                let major = (info.ulClassofDevice >> 8) & 0x1F;
                list.push(Device {
                    name: String::from_utf16_lossy(&info.szName[..n]),
                    address,
                    connected: info.fConnected.as_bool(),
                    battery: battery(address),
                    can_connect: major == 0x04,
                    le: false,
                });
                if BluetoothFindNextDevice(find, &mut info).is_err() {
                    break;
                }
            }
            let _ = BluetoothFindDeviceClose(find);
        }
    }
    // paired LE devices
    use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothLEDevice};
    use windows::Devices::Enumeration::DeviceInformation;
    if let Ok(found) = BluetoothLEDevice::GetDeviceSelectorFromPairingState(true).and_then(|q| DeviceInformation::FindAllAsyncAqsFilter(&q)).and_then(|op| op.get()) {
        for d in found {
            let Ok(id) = d.Id() else { continue };
            let Ok(dev) = BluetoothLEDevice::FromIdAsync(&id).and_then(|op| op.get()) else { continue };
            let address = dev.BluetoothAddress().unwrap_or(0);
            if list.iter().any(|x| x.address == address) {
                continue;
            }
            list.push(Device {
                name: dev.Name().map(|s| s.to_string()).unwrap_or_default(),
                address,
                connected: dev.ConnectionStatus().ok() == Some(BluetoothConnectionStatus::Connected),
                battery: battery(address),
                can_connect: false,
                le: true,
            });
        }
    }
    list.retain(|d| !d.name.is_empty());
    list.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    list
}

const KSPROPSETID_BTAUDIO: GUID = GUID::from_u128(0x7FA06C40_B8F6_4C7E_8556_E8C33A12E54D);

/// Sends the reconnect (0) or disconnect (1) one-shot to every audio endpoint of the device. True if one took it.
unsafe fn one_shot(address: u64, id: u32) -> bool {
    let Ok(e) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return false };
    let want = mac(address).to_lowercase();
    let mut sent = false;
    for flow in [eRender, eCapture] {
        let Ok(list) = e.EnumAudioEndpoints(flow, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0)) else { continue };
        for i in 0..list.GetCount().unwrap_or(0) {
            let Ok(ep) = list.Item(i) else { continue };
            let Some(ks_id) = (|| -> Option<String> {
                let topo: IDeviceTopology = ep.Activate(CLSCTX_ALL, None).ok()?;
                let other = topo.GetConnector(0).ok()?.GetConnectedTo().ok()?;
                let part: IPart = other.cast().ok()?;
                let filter = part.GetTopologyObject().ok()?;
                let id = filter.GetDeviceId().ok()?;
                let s = id.to_string().ok();
                CoTaskMemFree(Some(id.0 as *const _));
                s
            })() else {
                continue;
            };
            if !ks_id.to_lowercase().contains(&want) {
                continue;
            }
            let w: Vec<u16> = ks_id.encode_utf16().chain(Some(0)).collect();
            let Ok(dev) = e.GetDevice(PCWSTR(w.as_ptr())) else { continue };
            let Ok(ks) = dev.Activate::<IKsControl>(CLSCTX_ALL, None) else { continue };
            let mut prop = KSIDENTIFIER::default();
            prop.Anonymous.Anonymous.Set = KSPROPSETID_BTAUDIO;
            prop.Anonymous.Anonymous.Id = id;
            prop.Anonymous.Anonymous.Flags = KSPROPERTY_TYPE_GET;
            let mut got = 0u32;
            if ks.KsProperty(&prop, std::mem::size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut got).is_ok() {
                sent = true;
            }
        }
    }
    sent
}

/// Connects or disconnects a classic audio device, then waits (up to 10 s) for the change to show.
pub fn set_connected(address: u64, connect: bool) {
    if crate::network::dry_run() {
        return;
    }
    if get().pending.is_some() {
        return;
    }
    publish(|b| {
        b.pending = Some(address);
        b.error.clear();
    });
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let sent = unsafe { one_shot(address, if connect { 0 } else { 1 }) };
        let mut ok = false;
        if sent {
            let until = Instant::now() + Duration::from_secs(10);
            while Instant::now() < until {
                std::thread::sleep(Duration::from_millis(500));
                let list = read_devices();
                let done = list.iter().find(|d| d.address == address).is_some_and(|d| d.connected == connect);
                publish(|b| b.devices = list);
                if done {
                    ok = true;
                    break;
                }
            }
        }
        publish(|b| {
            b.pending = None;
            if !sent {
                b.error = "Use Windows Settings to manage this device".into();
            } else if !ok {
                b.error = if connect { "Failed to connect device. Is it powered on and in range?".into() } else { "Failed to disconnect device".into() };
            }
        });
    });
}

/// The battery: (percent, charging, plugged in) or None on a desktop.
pub fn battery() -> Option<(i32, bool, bool, String)> {
    use windows::Win32::System::Power::*;
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    if s.BatteryFlag & 128 != 0 || s.BatteryFlag == 255 {
        return None;
    }
    let charging = s.BatteryFlag & 8 != 0;
    let plugged = s.ACLineStatus == 1;
    // humanize's naturaldelta, roughly
    let natural = if s.BatteryLifeTime == u32::MAX || plugged {
        String::new()
    } else {
        let m = s.BatteryLifeTime / 60;
        match m {
            0 => "a moment".into(),
            1 => "a minute".into(),
            2..=59 => format!("{m} minutes"),
            60..=119 => "an hour".into(),
            _ => format!("{} hours", m / 60),
        }
    };
    Some((s.BatteryLifePercent.min(100) as i32, charging, plugged, natural))
}

// ---------------------------------------------------------------- discovery, pairing, forgetting
//
// Nearby unpaired devices come from two association-endpoint watchers (classic and LE), run only while the panel is
// open. Their events land on WinRT thread-pool threads, so they share one map; a generation number makes events
// from watchers that were already stopped harmless.

use std::collections::HashMap;
use std::sync::atomic::AtomicU32;
use windows::Devices::Enumeration::{
    DeviceInformation, DeviceInformationCustomPairing, DeviceInformationKind, DeviceInformationUpdate, DevicePairingKinds, DevicePairingRequestedEventArgs,
    DevicePairingResultStatus, DeviceUnpairingResultStatus, DeviceWatcher,
};
use windows::Foundation::TypedEventHandler;

static GENERATION: AtomicU32 = AtomicU32::new(0);

struct Discovery {
    watchers: Vec<DeviceWatcher>,
    /// id -> (endpoint, classic)
    seen: HashMap<String, (DeviceInformation, bool)>,
}

fn discovery() -> &'static Mutex<Discovery> {
    static D: OnceLock<Mutex<Discovery>> = OnceLock::new();
    D.get_or_init(|| Mutex::new(Discovery { watchers: Vec::new(), seen: HashMap::new() }))
}

/// The named devices seen so far, classic before LE when a dual-mode device shows up twice, by name.
fn publish_found() {
    let mut list: Vec<(Found, bool)> = {
        let d = discovery().lock().unwrap();
        d.seen
            .iter()
            .filter_map(|(id, (info, classic))| {
                let name = info.Name().map(|s| s.to_string()).unwrap_or_default();
                let name = name.trim().to_string();
                (!name.is_empty()).then(|| (Found { id: id.clone(), name }, *classic))
            })
            .collect()
    };
    list.sort_by(|a, b| a.0.name.to_lowercase().cmp(&b.0.name.to_lowercase()).then(b.1.cmp(&a.1)).then(a.0.id.cmp(&b.0.id)));
    list.dedup_by(|a, b| a.0.name == b.0.name);
    publish(|b| b.available = list.into_iter().map(|f| f.0).collect());
}

fn watcher(selector: windows::core::Result<windows::core::HSTRING>, classic: bool, generation: u32) -> windows::core::Result<DeviceWatcher> {
    let props: Vec<windows::core::HSTRING> = vec!["System.Devices.Aep.IsPresent".into()];
    let props = windows::Foundation::Collections::IIterable::<windows::core::HSTRING>::try_from(props)?;
    let w = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(&selector?, &props, DeviceInformationKind::AssociationEndpoint)?;
    let live = move || GENERATION.load(Ordering::SeqCst) == generation;
    w.Added(&TypedEventHandler::new(move |_, info: &Option<DeviceInformation>| {
        if let (true, Some(info)) = (live(), info) {
            discovery().lock().unwrap().seen.insert(info.Id()?.to_string(), (info.clone(), classic));
            publish_found();
        }
        Ok(())
    }))?;
    w.Updated(&TypedEventHandler::new(move |_, u: &Option<DeviceInformationUpdate>| {
        if let (true, Some(u)) = (live(), u) {
            let id = u.Id()?.to_string();
            if let Some((info, _)) = discovery().lock().unwrap().seen.get(&id) {
                let _ = info.Update(u);
            }
            publish_found();
        }
        Ok(())
    }))?;
    w.Removed(&TypedEventHandler::new(move |_, u: &Option<DeviceInformationUpdate>| {
        if let (true, Some(u)) = (live(), u) {
            discovery().lock().unwrap().seen.remove(&u.Id()?.to_string());
            publish_found();
        }
        Ok(())
    }))?;
    w.Start()?;
    Ok(w)
}

/// Starts or stops looking for unpaired devices (cheap to call with the same answer again).
pub fn discover(on: bool) {
    if get().discovering == on {
        return;
    }
    publish(|b| {
        b.discovering = on;
        if !on {
            b.available.clear();
        }
    });
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    // WinRT wants an MTA thread, and Start/Stop may take a moment: keep them off the UI thread
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        use windows::Devices::Bluetooth::{BluetoothDevice, BluetoothLEDevice};
        let mut d = discovery().lock().unwrap();
        for w in d.watchers.drain(..) {
            let _ = w.Stop();
        }
        d.seen.clear();
        if on && GENERATION.load(Ordering::SeqCst) == generation {
            for (sel, classic) in [(BluetoothDevice::GetDeviceSelectorFromPairingState(false), true), (BluetoothLEDevice::GetDeviceSelectorFromPairingState(false), false)] {
                if let Ok(w) = watcher(sel, classic, generation) {
                    d.watchers.push(w);
                }
            }
        }
    });
}

/// Pairs a found device, answering Windows' ceremony ourselves: plain confirmation and PIN display/compare are
/// accepted (the PIN shows in the panel); devices that want a PIN typed in are sent to Settings.
pub fn pair(id: &str) {
    if crate::network::dry_run() {
        return;
    }
    let b = get();
    if b.pairing.is_some() || b.forgetting.is_some() {
        return;
    }
    let Some((info, name)) = discovery()
        .lock()
        .unwrap()
        .seen
        .get(id)
        .map(|(i, _)| (i.clone(), i.Name().map(|s| s.to_string()).unwrap_or_default()))
    else {
        return;
    };
    let id = id.to_string();
    publish(|b| {
        b.pairing = Some(id.clone());
        b.pin.clear();
        b.error.clear();
    });
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let status = (|| -> windows::core::Result<DevicePairingResultStatus> {
            let custom = info.Pairing()?.Custom()?;
            let token = custom.PairingRequested(&TypedEventHandler::new(|_: &Option<DeviceInformationCustomPairing>, a: &Option<DevicePairingRequestedEventArgs>| {
                let Some(a) = a else { return Ok(()) };
                let kind = a.PairingKind()?;
                if kind == DevicePairingKinds::DisplayPin || kind == DevicePairingKinds::ConfirmPinMatch {
                    let pin = a.Pin()?.to_string();
                    publish(|b| b.pin = pin);
                    a.Accept()?;
                } else if kind == DevicePairingKinds::ConfirmOnly {
                    a.Accept()?;
                }
                Ok(())
            }))?;
            let kinds = DevicePairingKinds::ConfirmOnly | DevicePairingKinds::DisplayPin | DevicePairingKinds::ConfirmPinMatch;
            let result = custom.PairAsync(kinds)?.get();
            let _ = custom.RemovePairingRequested(token);
            result?.Status()
        })();
        let ok = matches!(status, Ok(DevicePairingResultStatus::Paired) | Ok(DevicePairingResultStatus::AlreadyPaired));
        if ok {
            discovery().lock().unwrap().seen.remove(&id);
            publish_found();
            let list = read_devices();
            publish(|b| b.devices = list);
        }
        publish(|b| {
            b.pairing = None;
            b.pin.clear();
            if !ok {
                b.error = match status {
                    Ok(DevicePairingResultStatus::AuthenticationTimeout) => format!("Pairing with {name} timed out"),
                    Ok(
                        DevicePairingResultStatus::RequiredHandlerNotRegistered
                        | DevicePairingResultStatus::RejectedByHandler
                        | DevicePairingResultStatus::InvalidCeremonyData
                        | DevicePairingResultStatus::ProtectionLevelCouldNotBeMet,
                    ) => format!("Pair {name} in Settings"),
                    _ => format!("Couldn't pair {name}"),
                };
            }
        });
    });
}

/// Unpairs a paired device (classic through bluetoothapis, LE through WinRT).
pub fn forget(address: u64) {
    if crate::network::dry_run() {
        return;
    }
    let b = get();
    if b.pairing.is_some() || b.forgetting.is_some() || b.pending.is_some() {
        return;
    }
    let Some(dev) = b.devices.iter().find(|d| d.address == address).cloned() else { return };
    publish(|b| {
        b.forgetting = Some(address);
        b.error.clear();
    });
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let ok = if dev.le {
            use windows::Devices::Bluetooth::BluetoothLEDevice;
            (|| -> windows::core::Result<bool> {
                let d = BluetoothLEDevice::FromBluetoothAddressAsync(address)?.get()?;
                let s = d.DeviceInformation()?.Pairing()?.UnpairAsync()?.get()?.Status()?;
                Ok(s == DeviceUnpairingResultStatus::Unpaired || s == DeviceUnpairingResultStatus::AlreadyUnpaired)
            })()
            .unwrap_or(false)
        } else {
            let a = BLUETOOTH_ADDRESS { Anonymous: BLUETOOTH_ADDRESS_0 { ullLong: address } };
            unsafe { BluetoothRemoveDevice(&a) == 0 }
        };
        let list = read_devices();
        publish(|b| {
            b.devices = list;
            b.forgetting = None;
            if !ok {
                b.error = format!("Couldn't forget {}", dev.name);
            }
        });
    });
}
