// DisplayBrightness for the primary monitor over DDC/CI (VCP 0x10), read once at start on a worker thread; writes
// are coalesced (only the newest value is sent) since DDC is slow. Internal laptop panels are not handled yet.

use std::sync::{Condvar, Mutex};

use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;

struct State {
    started: bool,
    available: bool,
    brightness: i32,
    max: u32,
    pending: Option<i32>,
}

static STATE: Mutex<State> = Mutex::new(State { started: false, available: false, brightness: -1, max: 100, pending: None });
static WAKE: Condvar = Condvar::new();

/// (available, brightness 0-100 or -1)
pub fn get() -> (bool, i32) {
    start();
    let s = STATE.lock().unwrap();
    (s.available, s.brightness)
}

pub fn set(v: i32) {
    let mut s = STATE.lock().unwrap();
    if !s.available {
        return;
    }
    s.brightness = v.clamp(0, 100);
    s.pending = Some(s.brightness);
    WAKE.notify_all();
}

unsafe fn with_monitor<T>(f: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
    let mut n = 0u32;
    GetNumberOfPhysicalMonitorsFromHMONITOR(mon, &mut n).ok()?;
    if n == 0 {
        return None;
    }
    let mut mons = vec![PHYSICAL_MONITOR::default(); n as usize];
    GetPhysicalMonitorsFromHMONITOR(mon, &mut mons).ok()?;
    let r = f(mons[0].hPhysicalMonitor);
    let _ = DestroyPhysicalMonitors(&mons);
    r
}

fn start() {
    let mut s = STATE.lock().unwrap();
    if s.started {
        return;
    }
    s.started = true;
    std::thread::spawn(|| {
        let read = unsafe {
            with_monitor(|h| {
                for _ in 0..3 {
                    let (mut cur, mut max) = (0u32, 0u32);
                    if GetVCPFeatureAndVCPFeatureReply(h, 0x10, None, &mut cur, Some(&mut max)) != 0 && max > 0 {
                        return Some((cur, max));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                None
            })
        };
        {
            let mut s = STATE.lock().unwrap();
            if let Some((cur, max)) = read {
                s.available = true;
                s.max = max;
                s.brightness = (cur * 100 / max) as i32;
            }
        }
        crate::host::notify();
        loop {
            let (v, max) = {
                let s = STATE.lock().unwrap();
                let mut s = WAKE.wait_while(s, |s| s.pending.is_none()).unwrap();
                (s.pending.take().unwrap(), s.max)
            };
            unsafe {
                with_monitor(|h| (SetVCPFeature(h, 0x10, v as u32 * max / 100) != 0).then_some(()));
            }
        }
    });
}
