// YASB's AudioOutput / AudioInput (core/services/volume, microphone): the default render and capture endpoints,
// their volume and mute, the device lists, setting the default device (IPolicyConfig), and the render device's app
// sessions. Core Audio's callbacks only mark the state stale and wake the UI thread; reads happen there.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::{implement, interface, Interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::{PKEY_Device_DeviceDesc, PKEY_Device_FriendlyName};
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub current: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flow {
    pub available: bool,
    pub device_name: String,
    pub devices: Vec<Device>,
    pub volume: i32,
    pub muted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppSession {
    pub name: String,
    pub exe: String,
    pub volume: i32,
    pub muted: bool,
}

static STALE: AtomicBool = AtomicBool::new(true);
/// Bumped by a volume/mute change notification (the OSD listens to it)
pub static CHANGES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn changed(volume: bool) {
    STALE.store(true, Ordering::SeqCst);
    if volume {
        CHANGES.fetch_add(1, Ordering::SeqCst);
    }
    crate::host::notify();
}

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeCallback;

impl IAudioEndpointVolumeCallback_Impl for VolumeCallback_Impl {
    fn OnNotify(&self, _data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        changed(true);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceCallback;

impl IMMNotificationClient_Impl for DeviceCallback_Impl {
    fn OnDeviceStateChanged(&self, _id: &PCWSTR, _state: DEVICE_STATE) -> windows::core::Result<()> {
        changed(false);
        Ok(())
    }
    fn OnDeviceAdded(&self, _id: &PCWSTR) -> windows::core::Result<()> {
        changed(false);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _id: &PCWSTR) -> windows::core::Result<()> {
        changed(false);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _flow: EDataFlow, _role: ERole, _id: &PCWSTR) -> windows::core::Result<()> {
        changed(false);
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _id: &PCWSTR, _key: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Undocumented, used by every "switch audio device" tool.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn GetMixFormat(&self, a: PCWSTR, b: *mut *mut u8) -> HRESULT;
    fn GetDeviceFormat(&self, a: PCWSTR, b: i32, c: *mut *mut u8) -> HRESULT;
    fn ResetDeviceFormat(&self, a: PCWSTR) -> HRESULT;
    fn SetDeviceFormat(&self, a: PCWSTR, b: *mut u8, c: *mut u8) -> HRESULT;
    fn GetProcessingPeriod(&self, a: PCWSTR, b: i32, c: *mut i64, d: *mut i64) -> HRESULT;
    fn SetProcessingPeriod(&self, a: PCWSTR, b: *mut i64) -> HRESULT;
    fn GetShareMode(&self, a: PCWSTR, b: *mut u8) -> HRESULT;
    fn SetShareMode(&self, a: PCWSTR, b: *mut u8) -> HRESULT;
    fn GetPropertyValue(&self, a: PCWSTR, b: *const PROPERTYKEY, c: *mut u8) -> HRESULT;
    fn SetPropertyValue(&self, a: PCWSTR, b: *const PROPERTYKEY, c: *mut u8) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
    fn SetEndpointVisibility(&self, a: PCWSTR, b: i32) -> HRESULT;
}
const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

struct Live {
    enumerator: IMMDeviceEnumerator,
    _client: IMMNotificationClient,
    /// The endpoints listened to, kept with their callback so the registration can be undone
    render: Option<(String, IAudioEndpointVolume, IAudioEndpointVolumeCallback)>,
    capture: Option<(String, IAudioEndpointVolume, IAudioEndpointVolumeCallback)>,
    output: Flow,
    input: Flow,
    apps: Vec<(AppSession, ISimpleAudioVolume)>,
}

thread_local! {
    static LIVE: RefCell<Option<Live>> = const { RefCell::new(None) };
}

unsafe fn pwstr(p: PWSTR) -> String {
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

unsafe fn device_name(d: &IMMDevice) -> String {
    let Ok(store) = d.OpenPropertyStore(STGM_READ) else { return String::new() };
    for key in [&PKEY_Device_FriendlyName, &PKEY_Device_DeviceDesc] {
        if let Ok(v) = store.GetValue(key) {
            if let Ok(s) = PropVariantToStringAlloc(&v) {
                let s = pwstr(s);
                if !s.is_empty() {
                    return s;
                }
            }
        }
    }
    String::new()
}

unsafe fn read_flow(e: &IMMDeviceEnumerator, flow: EDataFlow, slot: &mut Option<(String, IAudioEndpointVolume, IAudioEndpointVolumeCallback)>) -> Flow {
    let mut f = Flow::default();
    let default = e.GetDefaultAudioEndpoint(flow, if flow == eRender { eMultimedia } else { eConsole }).ok();
    let console = e.GetDefaultAudioEndpoint(flow, eConsole).ok().and_then(|d| d.GetId().ok()).map(|p| pwstr(p));
    if let Ok(list) = e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) {
        for i in 0..list.GetCount().unwrap_or(0) {
            if let Ok(d) = list.Item(i) {
                let id = d.GetId().map(|p| pwstr(p)).unwrap_or_default();
                f.devices.push(Device { current: Some(&id) == console.as_ref(), name: device_name(&d), id });
            }
        }
    }
    let Some(d) = default else {
        if let Some((_, v, cb)) = slot.take() {
            let _ = v.UnregisterControlChangeNotify(&cb);
        }
        return f;
    };
    f.available = true;
    f.device_name = device_name(&d);
    let id = d.GetId().map(|p| pwstr(p)).unwrap_or_default();
    // listen to the default endpoint (again, if it changed)
    if slot.as_ref().map(|s| &s.0) != Some(&id) {
        if let Some((_, v, cb)) = slot.take() {
            let _ = v.UnregisterControlChangeNotify(&cb);
        }
        if let Ok(v) = d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
            let cb: IAudioEndpointVolumeCallback = VolumeCallback.into();
            let _ = v.RegisterControlChangeNotify(&cb);
            *slot = Some((id, v, cb));
        }
    }
    if let Some((_, v, _)) = slot.as_ref() {
        f.volume = (v.GetMasterVolumeLevelScalar().unwrap_or(0.0) * 100.0).round() as i32;
        f.muted = v.GetMute().map(|b| b.as_bool()).unwrap_or(false);
    }
    f
}

fn init() -> Option<Live> {
    unsafe {
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let client: IMMNotificationClient = DeviceCallback.into();
        let _ = enumerator.RegisterEndpointNotificationCallback(&client);
        Some(Live { enumerator, _client: client, render: None, capture: None, output: Flow::default(), input: Flow::default(), apps: Vec::new() })
    }
}

fn with<R>(f: impl FnOnce(&mut Live) -> R) -> Option<R> {
    LIVE.with(|l| {
        let mut l = l.borrow_mut();
        if l.is_none() {
            *l = init();
        }
        l.as_mut().map(f)
    })
}

fn refresh_if_stale() {
    if STALE.swap(false, Ordering::SeqCst) {
        with(|l| unsafe {
            l.output = read_flow(&l.enumerator, eRender, &mut l.render);
            l.input = read_flow(&l.enumerator, eCapture, &mut l.capture);
        });
    }
}

pub fn output() -> Flow {
    refresh_if_stale();
    with(|l| l.output.clone()).unwrap_or_default()
}

pub fn input() -> Flow {
    refresh_if_stale();
    with(|l| l.input.clone()).unwrap_or_default()
}

fn endpoint(capture: bool, f: impl FnOnce(&IAudioEndpointVolume)) {
    refresh_if_stale();
    with(|l| {
        let slot = if capture { &l.capture } else { &l.render };
        if let Some((_, v, _)) = slot {
            f(v);
        }
    });
    STALE.store(true, Ordering::SeqCst);
}

pub fn set_volume(capture: bool, v: i32) {
    endpoint(capture, |e| unsafe {
        let _ = e.SetMasterVolumeLevelScalar(v.clamp(0, 100) as f32 / 100.0, std::ptr::null());
    });
}

pub fn set_muted(capture: bool, m: bool) {
    endpoint(capture, |e| unsafe {
        let _ = e.SetMute(m, std::ptr::null());
    });
}

pub fn toggle_mute(capture: bool) {
    let m = if capture { input().muted } else { output().muted };
    set_muted(capture, !m);
}

/// Makes a device the default for every role.
pub fn set_device(id: &str) {
    unsafe {
        let Ok(p) = CoCreateInstance::<_, IUnknown>(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL) else { return };
        let Ok(p) = p.cast::<IPolicyConfig>() else { return };
        let w: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
        for role in [eConsole, eMultimedia, eCommunications] {
            let _ = p.SetDefaultEndpoint(PCWSTR(w.as_ptr()), role);
        }
    }
    STALE.store(true, Ordering::SeqCst);
}

const IGNORED: [&str; 5] = ["taskhostw.exe", "audiodg.exe", "svchost.exe", "shellhost.exe", "shellexperiencehost.exe"];

fn title_case(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Re-reads the default render device's app sessions (one per grouping).
pub fn refresh_apps() -> Vec<AppSession> {
    with(|l| unsafe {
        l.apps.clear();
        let Ok(d) = l.enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else { return Vec::new() };
        let Ok(m) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { return Vec::new() };
        let Ok(list) = m.GetSessionEnumerator() else { return Vec::new() };
        let mut groups: Vec<GUID> = Vec::new();
        for i in 0..list.GetCount().unwrap_or(0) {
            let Ok(s) = list.GetSession(i) else { continue };
            let Ok(s2) = s.cast::<IAudioSessionControl2>() else { continue };
            let pid = s2.GetProcessId().unwrap_or(0);
            if pid == 0 {
                continue;
            }
            let exe = process_path(pid);
            let file = exe.rsplit('\\').next().unwrap_or("").to_lowercase();
            if file.is_empty() || IGNORED.contains(&file.as_str()) {
                continue;
            }
            let group = s2.GetGroupingParam().unwrap_or_default();
            if group != GUID::zeroed() && groups.contains(&group) {
                continue;
            }
            groups.push(group);
            let shown = s2.GetDisplayName().map(|p| pwstr(p)).unwrap_or_default();
            let name = if shown.is_empty() || shown.starts_with("ms-resource:") || shown.starts_with('@') {
                let n = exe.rsplit('\\').next().unwrap_or("");
                title_case(n.strip_suffix(".exe").or(n.strip_suffix(".EXE")).unwrap_or(n))
            } else {
                shown
            };
            let Ok(v) = s.cast::<ISimpleAudioVolume>() else { continue };
            let app = AppSession {
                name,
                exe,
                volume: (v.GetMasterVolume().unwrap_or(0.0) * 100.0).round() as i32,
                muted: v.GetMute().map(|b| b.as_bool()).unwrap_or(false),
            };
            l.apps.push((app, v));
        }
        l.apps.iter().map(|a| a.0.clone()).collect()
    })
    .unwrap_or_default()
}

pub fn set_app_volume(key: usize, v: i32) {
    with(|l| unsafe {
        if let Some((_, s)) = l.apps.get(key) {
            let _ = s.SetMasterVolume(v.clamp(0, 100) as f32 / 100.0, std::ptr::null());
        }
    });
}

pub fn set_app_muted(key: usize, m: bool) {
    with(|l| unsafe {
        if let Some((_, s)) = l.apps.get(key) {
            let _ = s.SetMute(m, std::ptr::null());
        }
    });
}

fn process_path(pid: u32) -> String {
    use windows::Win32::System::Threading::*;
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(p);
        if ok {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        }
    }
}
