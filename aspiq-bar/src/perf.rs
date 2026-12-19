// CPU, memory, GPU, network and system drive figures for the dashboard
// (specs/FrameDashboard.md 6 and 8, FrameDashboard-Performance.md 6).
//
// A sampler thread runs while someone calls want() (at least once a second); it stops ~3 s after the last call and
// starts again on the next one. Histories and session network totals survive stop/start; the stopped gap is not
// counted. Every failure reads as 0; nothing here panics.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, LUID};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
use windows::Win32::NetworkManagement::IpHelper::{GetBestInterfaceEx, GetIfEntry2, MIB_IF_ROW2};
use windows::Win32::Networking::WinSock::{AF_INET, IN_ADDR, IN_ADDR_0, SOCKADDR, SOCKADDR_IN};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32, LOAD_LIBRARY_FLAGS};
use windows::Win32::System::Performance::*;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, GlobalMemoryStatusEx, RelationProcessorCore, MEMORYSTATUSEX,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};

pub const HISTORY: usize = 60;

#[derive(Clone, Default, Debug)]
pub struct Perf {
    /// % (0..100)
    pub cpu: f32,
    /// current CPU clock, MHz
    pub cpu_mhz: f32,
    pub cores_physical: u32,
    pub cores_total: u32,
    /// trimmed ProcessorNameString (or sensors.json's cpu.name)
    pub cpu_name: String,
    /// °C, 0 when unknown (only from sensors.json)
    pub cpu_temp: f32,
    pub mem_percent: f32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub gpu: f32,
    pub gpu_name: String,
    /// °C, 0 when unknown
    pub gpu_temp: f32,
    pub vram_used: u64,
    pub vram_total: u64,
    /// bytes per second
    pub down: f64,
    pub up: f64,
    /// bytes since the sampler first started
    pub session_down: u64,
    pub session_up: u64,
    /// system drive, bytes (0, 0 before the first reading)
    pub disk_used: u64,
    pub disk_free: u64,
    /// the last HISTORY one-second samples, oldest first (kept across stop/start)
    pub cpu_hist: Vec<f32>,
    pub gpu_hist: Vec<f32>,
    pub mem_hist: Vec<f32>,
    pub down_hist: Vec<f32>,
    pub up_hist: Vec<f32>,
}

struct Shared {
    snap: Perf,
    last_want: Option<Instant>,
    running: bool,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    snap: Perf {
        cpu: 0.0,
        cpu_mhz: 0.0,
        cores_physical: 0,
        cores_total: 0,
        cpu_name: String::new(),
        cpu_temp: 0.0,
        mem_percent: 0.0,
        mem_used: 0,
        mem_total: 0,
        gpu: 0.0,
        gpu_name: String::new(),
        gpu_temp: 0.0,
        vram_used: 0,
        vram_total: 0,
        down: 0.0,
        up: 0.0,
        session_down: 0,
        session_up: 0,
        disk_used: 0,
        disk_free: 0,
        cpu_hist: Vec::new(),
        gpu_hist: Vec::new(),
        mem_hist: Vec::new(),
        down_hist: Vec::new(),
        up_hist: Vec::new(),
    },
    last_want: None,
    running: false,
});

const STOP_AFTER: Duration = Duration::from_secs(3);
const PERIOD: Duration = Duration::from_secs(1);
const DISK_EVERY: Duration = Duration::from_secs(60);

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Keeps the sampler running: call at least once a second while the figures are shown; it stops ~3 s after the last call.
pub fn want() {
    let mut s = shared();
    s.last_want = Some(Instant::now());
    if !s.running {
        s.running = true;
        let ok = std::thread::Builder::new().name("perf".into()).spawn(run).is_ok();
        if !ok {
            s.running = false;
        }
    }
}

/// The latest figures.
pub fn get() -> Perf {
    shared().snap.clone()
}

/// Seconds since boot.
pub fn uptime() -> u64 {
    unsafe { windows::Win32::System::SystemInformation::GetTickCount64() / 1000 }
}

// ---------------------------------------------------------------- thread

fn run() {
    let mut sampler = Sampler::new();
    // the static figures right away, so the first second isn't blank
    {
        let mut s = shared();
        sampler.fill_static(&mut s.snap);
    }
    crate::host::notify();
    loop {
        std::thread::sleep(PERIOD);
        {
            let mut s = shared();
            let idle = s.last_want.map_or(true, |t| t.elapsed() > STOP_AFTER);
            if idle {
                s.running = false;
                return;
            }
        }
        let sample = sampler.sample();
        {
            let mut s = shared();
            sample.apply(&mut s.snap);
        }
        crate::host::notify();
    }
}

fn push(hist: &mut Vec<f32>, v: f32) {
    hist.push(v);
    if hist.len() > HISTORY {
        let extra = hist.len() - HISTORY;
        hist.drain(..extra);
    }
}

/// One tick's readings (computed without holding the lock).
struct Sample {
    cpu: f32,
    cpu_mhz: f32,
    cpu_name: String,
    cpu_temp: f32,
    mem: Mem,
    gpu: f32,
    gpu_name: String,
    gpu_temp: f32,
    vram_used: u64,
    vram_total: u64,
    down: f64,
    up: f64,
    down_bytes: u64,
    up_bytes: u64,
    disk: Option<(u64, u64)>,
}

impl Sample {
    fn apply(self, p: &mut Perf) {
        p.cpu = self.cpu;
        p.cpu_mhz = self.cpu_mhz;
        p.cpu_name = self.cpu_name;
        p.cpu_temp = self.cpu_temp;
        p.mem_percent = self.mem.percent;
        p.mem_used = self.mem.used;
        p.mem_total = self.mem.total;
        p.gpu = self.gpu;
        p.gpu_name = self.gpu_name;
        p.gpu_temp = self.gpu_temp;
        p.vram_used = self.vram_used;
        p.vram_total = self.vram_total;
        p.down = self.down;
        p.up = self.up;
        p.session_down = p.session_down.saturating_add(self.down_bytes);
        p.session_up = p.session_up.saturating_add(self.up_bytes);
        if let Some((used, free)) = self.disk {
            p.disk_used = used;
            p.disk_free = free;
        }
        push(&mut p.cpu_hist, self.cpu);
        push(&mut p.gpu_hist, self.gpu);
        push(&mut p.mem_hist, self.mem.percent);
        push(&mut p.down_hist, self.down as f32);
        push(&mut p.up_hist, self.up as f32);
    }
}

struct Sampler {
    pdh: Option<Pdh>,
    cpu_name: String,
    cores_physical: u32,
    cores_total: u32,
    base_mhz: f32,
    gpu: Option<Adapter>,
    nvml: Option<Nvml>,
    net_if: u32,
    net_prev: Option<(u64, u64, Instant)>,
    disk: Option<(u64, u64)>,
    disk_at: Option<Instant>,
}

impl Sampler {
    fn new() -> Self {
        let (cores_physical, cores_total) = cores();
        let gpu = best_adapter();
        let nvml = match &gpu {
            Some(a) if a.vendor == 0x10DE => Nvml::load(&a.name),
            _ => None,
        };
        let mut s = Sampler {
            pdh: None,
            cpu_name: reg_sz(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString")
                .map(|n| n.split_whitespace().collect::<Vec<_>>().join(" "))
                .unwrap_or_default(),
            cores_physical,
            cores_total,
            base_mhz: reg_dword(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "~MHz").unwrap_or(0) as f32,
            gpu,
            nvml,
            net_if: 0,
            net_prev: None,
            disk: None,
            disk_at: None,
        };
        s.pdh = Pdh::open(s.gpu.as_ref().map(|a| a.luid_tag.clone()));
        if let Some(p) = &s.pdh {
            p.collect();
        }
        s.net_read(); // baseline: the stopped gap is never counted
        s.disk_refresh();
        s
    }

    fn fill_static(&mut self, p: &mut Perf) {
        p.cores_physical = self.cores_physical;
        p.cores_total = self.cores_total;
        let sensors = Sensors::read();
        p.cpu_name = sensors.cpu_name.clone().unwrap_or_else(|| self.cpu_name.clone());
        if let Some(a) = &self.gpu {
            p.gpu_name = sensors.gpu_name.clone().unwrap_or_else(|| a.name.clone());
            p.vram_total = a.vram;
        }
        let m = mem();
        p.mem_percent = m.percent;
        p.mem_used = m.used;
        p.mem_total = m.total;
        if let Some((used, free)) = self.disk {
            p.disk_used = used;
            p.disk_free = free;
        }
    }

    fn sample(&mut self) -> Sample {
        let sensors = Sensors::read();
        let (mut cpu, mut perf_pct, mut gpu, mut vram_used) = (0.0, 0.0, 0.0, 0);
        if let Some(p) = &self.pdh {
            p.collect();
            cpu = p.cpu().clamp(0.0, 100.0) as f32;
            perf_pct = p.cpu_perf();
            gpu = p.gpu_util().clamp(0.0, 100.0) as f32;
            vram_used = p.vram_used();
        }
        let cpu_mhz = sensors.cpu_clock.unwrap_or((perf_pct / 100.0) as f32 * self.base_mhz);
        let gpu_temp = sensors.gpu_temp.or_else(|| self.nvml.as_ref().map(|n| n.temp())).unwrap_or(0.0);
        let (down, up, down_bytes, up_bytes) = self.net_read();
        if self.disk_at.map_or(true, |t| t.elapsed() >= DISK_EVERY) {
            self.disk_refresh();
        }
        Sample {
            cpu,
            cpu_mhz,
            cpu_name: sensors.cpu_name.unwrap_or_else(|| self.cpu_name.clone()),
            cpu_temp: sensors.cpu_temp.unwrap_or(0.0),
            mem: mem(),
            gpu,
            gpu_name: sensors.gpu_name.or_else(|| self.gpu.as_ref().map(|a| a.name.clone())).unwrap_or_default(),
            gpu_temp,
            vram_used,
            vram_total: self.gpu.as_ref().map_or(0, |a| a.vram),
            down,
            up,
            down_bytes,
            up_bytes,
            disk: self.disk,
        }
    }

    /// (down B/s, up B/s, down bytes, up bytes) since the previous reading.
    fn net_read(&mut self) -> (f64, f64, u64, u64) {
        let idx = best_interface();
        if idx != self.net_if {
            self.net_if = idx;
            self.net_prev = None;
        }
        let now = Instant::now();
        let Some((inb, outb)) = if_octets(idx) else {
            self.net_prev = None;
            return (0.0, 0.0, 0, 0);
        };
        let out = match self.net_prev {
            Some((pi, po, pt)) => {
                let din = inb.saturating_sub(pi);
                let dout = outb.saturating_sub(po);
                let dt = now.duration_since(pt).as_secs_f64().max(0.001);
                (din as f64 / dt, dout as f64 / dt, din, dout)
            }
            None => (0.0, 0.0, 0, 0),
        };
        self.net_prev = Some((inb, outb, now));
        out
    }

    fn disk_refresh(&mut self) {
        self.disk_at = Some(Instant::now());
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let path = HSTRING::from(format!("{}\\", drive.trim_end_matches('\\')));
        let (mut total, mut free) = (0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(&path, None, Some(&mut total), Some(&mut free)) }.is_ok() && total > 0 {
            self.disk = Some((total.saturating_sub(free), free));
        }
    }
}

// ---------------------------------------------------------------- PDH

const PDH_MORE_DATA: u32 = 0x800007D2;
// PDH_FMT_NOCAP100 is not in the windows crate
const DOUBLE_NOCAP: PDH_FMT = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000); // PDH_FMT_NOCAP100 = 0x8000

struct Pdh {
    query: isize,
    cpu: Option<isize>,
    cpu_perf: Option<isize>,
    gpu_engine: Option<isize>,
    gpu_mem: Option<isize>,
    /// "luid_0x00000000_0x0000d1b2" (lowercase), the chosen adapter's instance prefix
    luid: Option<String>,
}

impl Pdh {
    fn open(luid: Option<String>) -> Option<Pdh> {
        unsafe {
            let mut query = 0isize;
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != ERROR_SUCCESS.0 {
                return None;
            }
            let add = |path: &str| -> Option<isize> {
                let mut c = 0isize;
                (PdhAddEnglishCounterW(query, &HSTRING::from(path), 0, &mut c) == ERROR_SUCCESS.0).then_some(c)
            };
            let cpu = add(r"\Processor Information(_Total)\% Processor Utility")
                .or_else(|| add(r"\Processor Information(_Total)\% Processor Time"))
                .or_else(|| add(r"\Processor(_Total)\% Processor Time"));
            let cpu_perf = add(r"\Processor Information(_Total)\% Processor Performance");
            let (gpu_engine, gpu_mem) = if luid.is_some() {
                (add(r"\GPU Engine(*)\Utilization Percentage"), add(r"\GPU Adapter Memory(*)\Dedicated Usage"))
            } else {
                (None, None)
            };
            Some(Pdh { query, cpu, cpu_perf, gpu_engine, gpu_mem, luid })
        }
    }

    fn collect(&self) {
        unsafe {
            let _ = PdhCollectQueryData(self.query);
        }
    }

    fn value(c: Option<isize>) -> f64 {
        let Some(c) = c else { return 0.0 };
        unsafe {
            let mut v = PDH_FMT_COUNTERVALUE::default();
            if PdhGetFormattedCounterValue(c, DOUBLE_NOCAP, None, &mut v) == ERROR_SUCCESS.0
                && v.CStatus == 0
            {
                let d = v.Anonymous.doubleValue;
                if d.is_finite() {
                    return d.max(0.0);
                }
            }
            0.0
        }
    }

    fn cpu(&self) -> f64 {
        Self::value(self.cpu)
    }

    fn cpu_perf(&self) -> f64 {
        Self::value(self.cpu_perf)
    }

    /// (instance name, value) for every instance of a wildcard counter.
    fn array(c: Option<isize>, format: PDH_FMT) -> Vec<(String, f64, i64)> {
        let Some(c) = c else { return Vec::new() };
        unsafe {
            for _ in 0..3 {
                let (mut size, mut count) = (0u32, 0u32);
                let r = PdhGetFormattedCounterArrayW(c, format, &mut size, &mut count, None);
                if r != PDH_MORE_DATA || size == 0 {
                    return Vec::new();
                }
                // u64 storage keeps the items aligned
                let mut buf = vec![0u64; (size as usize + 7) / 8];
                let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
                let r = PdhGetFormattedCounterArrayW(c, format, &mut size, &mut count, Some(items));
                if r == PDH_MORE_DATA {
                    continue; // instances appeared in between
                }
                if r != ERROR_SUCCESS.0 {
                    return Vec::new();
                }
                let mut out = Vec::with_capacity(count as usize);
                for i in 0..count as usize {
                    let it = &*items.add(i);
                    if it.FmtValue.CStatus != 0 || it.szName.is_null() {
                        continue;
                    }
                    let name = it.szName.to_string().unwrap_or_default().to_ascii_lowercase();
                    out.push((name, it.FmtValue.Anonymous.doubleValue, it.FmtValue.Anonymous.largeValue));
                }
                return out;
            }
            Vec::new()
        }
    }

    /// Task Manager style: sum the adapter's engines per engine type, the busiest type wins.
    fn gpu_util(&self) -> f64 {
        let Some(luid) = &self.luid else { return 0.0 };
        let mut per_type: Vec<(String, f64)> = Vec::new();
        for (name, v, _) in Self::array(self.gpu_engine, DOUBLE_NOCAP) {
            if !name.contains(luid.as_str()) || !v.is_finite() || v <= 0.0 {
                continue;
            }
            let ty = name.rsplit_once("engtype_").map_or("", |(_, t)| t).to_string();
            match per_type.iter_mut().find(|(t, _)| *t == ty) {
                Some((_, s)) => *s += v,
                None => per_type.push((ty, v)),
            }
        }
        per_type.into_iter().map(|(_, v)| v).fold(0.0, f64::max)
    }

    fn vram_used(&self) -> u64 {
        let Some(luid) = &self.luid else { return 0 };
        Self::array(self.gpu_mem, PDH_FMT_LARGE)
            .into_iter()
            .filter(|(name, _, _)| name.contains(luid.as_str()))
            .map(|(_, _, v)| v.max(0) as u64)
            .sum()
    }
}

impl Drop for Pdh {
    fn drop(&mut self) {
        unsafe {
            let _ = PdhCloseQuery(self.query);
        }
    }
}

// ---------------------------------------------------------------- CPU / memory

fn reg_dword(key: &str, value: &str) -> Option<u32> {
    unsafe {
        let mut v = 0u32;
        let mut size = 4u32;
        let r = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut _),
            Some(&mut size),
        );
        (r == ERROR_SUCCESS).then_some(v)
    }
}

fn reg_sz(key: &str, value: &str) -> Option<String> {
    unsafe {
        let mut buf = [0u16; 512];
        let mut size = (buf.len() * 2) as u32;
        let r = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        );
        if r != ERROR_SUCCESS {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]))
    }
}

/// (physical cores, logical processors)
fn cores() -> (u32, u32) {
    unsafe {
        let mut len = 0u32;
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len);
        if len == 0 {
            return (0, 0);
        }
        let mut buf = vec![0u64; (len as usize + 7) / 8];
        let base = buf.as_mut_ptr() as *mut u8;
        if GetLogicalProcessorInformationEx(RelationProcessorCore, Some(base as *mut _), &mut len).is_err() {
            return (0, 0);
        }
        let (mut physical, mut logical) = (0u32, 0u32);
        let mut off = 0usize;
        while off + std::mem::size_of::<u32>() * 2 <= len as usize {
            let info = &*(base.add(off) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX);
            if info.Size == 0 {
                break;
            }
            if info.Relationship == RelationProcessorCore {
                physical += 1;
                let p = &info.Anonymous.Processor;
                let masks = std::slice::from_raw_parts(p.GroupMask.as_ptr(), p.GroupCount.max(1) as usize);
                logical += masks.iter().map(|m| m.Mask.count_ones()).sum::<u32>();
            }
            off += info.Size as usize;
        }
        (physical, logical)
    }
}

#[derive(Default)]
struct Mem {
    percent: f32,
    used: u64,
    total: u64,
}

fn mem() -> Mem {
    unsafe {
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if GlobalMemoryStatusEx(&mut m).is_err() {
            return Mem::default();
        }
        Mem {
            percent: m.dwMemoryLoad as f32,
            used: m.ullTotalPhys.saturating_sub(m.ullAvailPhys),
            total: m.ullTotalPhys,
        }
    }
}

// ---------------------------------------------------------------- GPU

struct Adapter {
    name: String,
    vendor: u32,
    vram: u64,
    luid_tag: String,
}

fn luid_tag(l: LUID) -> String {
    format!("luid_0x{:08x}_0x{:08x}", l.HighPart as u32, l.LowPart)
}

/// The hardware adapter with the most dedicated memory (software/WARP adapters skipped).
fn best_adapter() -> Option<Adapter> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut best: Option<Adapter> = None;
        for i in 0..16 {
            let Ok(adapter) = factory.EnumAdapters1(i) else { break };
            let Ok(d) = adapter.GetDesc1() else { continue };
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || (d.VendorId == 0x1414 && d.DeviceId == 0x8c) {
                continue;
            }
            let vram = d.DedicatedVideoMemory as u64;
            if best.as_ref().map_or(true, |b| vram > b.vram) {
                let n = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
                best = Some(Adapter {
                    name: String::from_utf16_lossy(&d.Description[..n]).trim().to_string(),
                    vendor: d.VendorId,
                    vram,
                    luid_tag: luid_tag(d.AdapterLuid),
                });
            }
        }
        best
    }
}

type NvmlRet = i32;
type NvmlDevice = *mut core::ffi::c_void;

/// NVIDIA's management library, loaded at run time (only for NVIDIA adapters).
struct Nvml {
    device: NvmlDevice,
    get_temp: unsafe extern "C" fn(NvmlDevice, u32, *mut u32) -> NvmlRet,
    shutdown: unsafe extern "C" fn() -> NvmlRet,
}

// the device handle is only used from the sampler thread that created it
unsafe impl Send for Nvml {}

impl Nvml {
    fn load(adapter_name: &str) -> Option<Nvml> {
        unsafe {
            let lib = LoadLibraryExW(&HSTRING::from("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                .or_else(|_| {
                    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
                    let path = format!(r"{}\NVIDIA Corporation\NVSMI\nvml.dll", pf);
                    LoadLibraryExW(&HSTRING::from(path), None, LOAD_LIBRARY_FLAGS(0))
                })
                .ok()?;
            let sym = |name: &[u8]| GetProcAddress(lib, windows::core::PCSTR(name.as_ptr()));
            let init: unsafe extern "C" fn() -> NvmlRet = std::mem::transmute(sym(b"nvmlInit_v2\0")?);
            let shutdown: unsafe extern "C" fn() -> NvmlRet = std::mem::transmute(sym(b"nvmlShutdown\0")?);
            let by_index: unsafe extern "C" fn(u32, *mut NvmlDevice) -> NvmlRet =
                std::mem::transmute(sym(b"nvmlDeviceGetHandleByIndex_v2\0")?);
            let get_temp: unsafe extern "C" fn(NvmlDevice, u32, *mut u32) -> NvmlRet =
                std::mem::transmute(sym(b"nvmlDeviceGetTemperature\0")?);
            let count: Option<unsafe extern "C" fn(*mut u32) -> NvmlRet> =
                sym(b"nvmlDeviceGetCount_v2\0").map(|f| std::mem::transmute(f));
            let get_name: Option<unsafe extern "C" fn(NvmlDevice, *mut u8, u32) -> NvmlRet> =
                sym(b"nvmlDeviceGetName\0").map(|f| std::mem::transmute(f));
            if init() != 0 {
                return None;
            }
            let mut n = 1u32;
            if let Some(count) = count {
                if count(&mut n) != 0 {
                    n = 1;
                }
            }
            // prefer the device whose name matches the DXGI adapter, else the first one
            let mut chosen: NvmlDevice = std::ptr::null_mut();
            for i in 0..n.max(1) {
                let mut dev: NvmlDevice = std::ptr::null_mut();
                if by_index(i, &mut dev) != 0 || dev.is_null() {
                    continue;
                }
                if chosen.is_null() {
                    chosen = dev;
                }
                if let Some(get_name) = get_name {
                    let mut buf = [0u8; 96];
                    if get_name(dev, buf.as_mut_ptr(), buf.len() as u32) == 0 {
                        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                        let name = String::from_utf8_lossy(&buf[..len]);
                        if name.trim().eq_ignore_ascii_case(adapter_name.trim()) {
                            chosen = dev;
                            break;
                        }
                    }
                }
            }
            if chosen.is_null() {
                shutdown();
                return None;
            }
            Some(Nvml { device: chosen, get_temp, shutdown })
        }
    }

    fn temp(&self) -> f32 {
        unsafe {
            let mut t = 0u32;
            // NVML_TEMPERATURE_GPU = 0
            if (self.get_temp)(self.device, 0, &mut t) == 0 && t < 200 {
                t as f32
            } else {
                0.0
            }
        }
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown)();
        }
    }
}

// ---------------------------------------------------------------- network / disk

/// The interface that would carry internet traffic (a route lookup; nothing is sent).
fn best_interface() -> u32 {
    unsafe {
        let addr = SOCKADDR_IN {
            sin_family: AF_INET,
            sin_port: 0,
            sin_addr: IN_ADDR { S_un: IN_ADDR_0 { S_addr: u32::from_ne_bytes([8, 8, 8, 8]) } },
            sin_zero: [0; 8],
        };
        let mut idx = 0u32;
        if GetBestInterfaceEx(&addr as *const SOCKADDR_IN as *const SOCKADDR, &mut idx) == 0 {
            idx
        } else {
            0
        }
    }
}

/// (in octets, out octets) of an interface.
fn if_octets(idx: u32) -> Option<(u64, u64)> {
    if idx == 0 {
        return None;
    }
    unsafe {
        let mut row = MIB_IF_ROW2 { InterfaceIndex: idx, ..Default::default() };
        (GetIfEntry2(&mut row) == ERROR_SUCCESS).then_some((row.InOctets, row.OutOctets))
    }
}

// ---------------------------------------------------------------- sensors.json

/// Optional figures from `%ProgramFiles%\yasbelestia\sensors.json` (used only when under 10 s old).
#[derive(Default)]
struct Sensors {
    cpu_name: Option<String>,
    cpu_temp: Option<f32>,
    cpu_clock: Option<f32>,
    gpu_name: Option<String>,
    gpu_temp: Option<f32>,
}

impl Sensors {
    fn read() -> Sensors {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
        let path = std::path::Path::new(&pf).join("yasbelestia").join("sensors.json");
        let Ok(text) = std::fs::read_to_string(&path) else { return Sensors::default() };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')) else {
            return Sensors::default();
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        let Some(t) = v.get("time").and_then(|t| t.as_f64()) else { return Sensors::default() };
        if (now - t).abs() >= 10.0 {
            return Sensors::default();
        }
        let s = |a: &str, b: &str| {
            v.get(a).and_then(|o| o.get(b)).and_then(|x| x.as_str()).map(|x| x.trim().to_string()).filter(|x| !x.is_empty())
        };
        let f = |a: &str, b: &str| {
            v.get(a).and_then(|o| o.get(b)).and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x > 0.0).map(|x| x as f32)
        };
        Sensors {
            cpu_name: s("cpu", "name"),
            cpu_temp: f("cpu", "temp"),
            cpu_clock: f("cpu", "clock"),
            gpu_name: s("gpu", "name"),
            gpu_temp: f("gpu", "temp"),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore]
    fn live_readings() {
        for i in 0..6 {
            super::want();
            std::thread::sleep(std::time::Duration::from_millis(1000));
            let p = super::get();
            println!(
                "t{i}: cpu {:.1}% {:.0} MHz {}/{} cores '{}' temp {:.0} | mem {:.0}% {:.2}/{:.2} GiB | gpu {:.1}% '{}' {:.0}C vram {:.2}/{:.2} GiB | net down {:.0} B/s up {:.0} B/s session {}/{} | disk used {:.1} GiB free {:.1} GiB | hist {}",
                p.cpu, p.cpu_mhz, p.cores_physical, p.cores_total, p.cpu_name, p.cpu_temp,
                p.mem_percent, p.mem_used as f64 / 1073741824.0, p.mem_total as f64 / 1073741824.0,
                p.gpu, p.gpu_name, p.gpu_temp, p.vram_used as f64 / 1073741824.0, p.vram_total as f64 / 1073741824.0,
                p.down, p.up, p.session_down, p.session_up,
                p.disk_used as f64 / 1073741824.0, p.disk_free as f64 / 1073741824.0, p.cpu_hist.len()
            );
        }
        // stop, then restart: histories and session totals persist
        std::thread::sleep(std::time::Duration::from_secs(5));
        let before = super::get();
        super::want();
        std::thread::sleep(std::time::Duration::from_millis(2500));
        let after = super::get();
        println!("restart: hist {} -> {}, session down {} -> {}, uptime {} s",
            before.cpu_hist.len(), after.cpu_hist.len(), before.session_down, after.session_down, super::uptime());
    }
}
