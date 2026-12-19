// Audio levels of the default output (specs/FrameDashboard.md 8): WASAPI loopback capture of the default render
// endpoint, mixed down to mono, a 2048-sample Hann window, a radix-2 FFT, log-spaced bands 40 Hz..16 kHz in dB with
// auto-gain, then attack/decay smoothing. One capture thread runs while any band count is wanted and serves all of them.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

const N: usize = 2048;
const LO_HZ: f32 = 40.0;
const HI_HZ: f32 = 16000.0;
/// dB below the auto-gain reference that maps to 0
const RANGE_DB: f32 = 45.0;
/// the reference (loudest recent band) maps to this
const TOP: f32 = 0.9;
/// the reference never drops below this, so near-silence isn't amplified into noise
const REF_FLOOR_DB: f32 = -50.0;
const ATTACK_S: f32 = 0.025;
const DECAY_S: f32 = 0.3;
const LINGER: Duration = Duration::from_secs(1);

struct Shared {
    running: bool,
    /// band count -> last want()
    wanted: HashMap<usize, Instant>,
    /// band count -> current levels
    out: HashMap<usize, Vec<f32>>,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);
#[cfg(test)]
static CAPTURED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Keeps a `bands`-band analyser running: call every frame while shown; it stops ~1 s after the last call.
pub fn want(bands: usize) {
    if bands == 0 {
        return;
    }
    let mut g = SHARED.lock().unwrap();
    let s = g.get_or_insert_with(|| Shared { running: false, wanted: HashMap::new(), out: HashMap::new() });
    s.wanted.insert(bands, Instant::now());
    if !s.running {
        s.running = true;
        if std::thread::Builder::new().name("levels".into()).spawn(capture_thread).is_err() {
            s.running = false;
        }
    }
}

/// The `bands` smoothed levels 0..1, lowest frequency first (zeros when not running).
pub fn levels(bands: usize) -> Vec<f32> {
    let g = SHARED.lock().unwrap();
    g.as_ref().and_then(|s| s.out.get(&bands).cloned()).unwrap_or_else(|| vec![0.0; bands])
}

// ---------------------------------------------------------------- FFT

struct Fft {
    window: Vec<f32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
    rev: Vec<usize>,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Fft {
    fn new() -> Fft {
        let bits = N.trailing_zeros();
        Fft {
            window: (0..N).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / (N - 1) as f32).cos()).collect(),
            cos: (0..N / 2).map(|i| (2.0 * PI * i as f32 / N as f32).cos()).collect(),
            sin: (0..N / 2).map(|i| -(2.0 * PI * i as f32 / N as f32).sin()).collect(),
            rev: (0..N).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect(),
            re: vec![0.0; N],
            im: vec![0.0; N],
        }
    }

    /// Windowed magnitude spectrum of `x` (N samples), normalised so a full-scale sine peaks near 1.0. N/2+1 bins.
    fn magnitudes(&mut self, x: &[f32], out: &mut Vec<f32>) {
        for i in 0..N {
            let j = self.rev[i];
            self.re[j] = x[i] * self.window[i];
            self.im[j] = 0.0;
        }
        let mut len = 2;
        while len <= N {
            let half = len / 2;
            let step = N / len;
            for start in (0..N).step_by(len) {
                for k in 0..half {
                    let (wr, wi) = (self.cos[k * step], self.sin[k * step]);
                    let (a, b) = (start + k, start + k + half);
                    let tr = self.re[b] * wr - self.im[b] * wi;
                    let ti = self.re[b] * wi + self.im[b] * wr;
                    self.re[b] = self.re[a] - tr;
                    self.im[b] = self.im[a] - ti;
                    self.re[a] += tr;
                    self.im[a] += ti;
                }
            }
            len *= 2;
        }
        // Hann coherent gain 0.5: a full-scale sine gives |X| = N/4
        let norm = 4.0 / N as f32;
        out.clear();
        out.extend((0..=N / 2).map(|k| (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() * norm));
    }
}

// ---------------------------------------------------------------- bands

struct Analyser {
    bands: usize,
    /// (lo bin, hi bin exclusive, centre bin as a float) per band
    edges: Vec<(usize, usize, f32)>,
    /// dB tilt per band (+3 dB/octave around 1 kHz, music falls off towards the highs)
    tilt: Vec<f32>,
    reference: f32,
    levels: Vec<f32>,
    rate: f32,
}

impl Analyser {
    fn new(bands: usize, rate: f32) -> Analyser {
        let df = rate / N as f32;
        let hi = HI_HZ.min(rate * 0.45);
        let f = |i: usize| LO_HZ * (hi / LO_HZ).powf(i as f32 / bands as f32);
        let mut edges = Vec::new();
        let mut tilt = Vec::new();
        for i in 0..bands {
            let (a, b) = (f(i), f(i + 1));
            let centre = (a * b).sqrt();
            let lo = (a / df).ceil() as usize;
            let hi = ((b / df).ceil() as usize).min(N / 2 + 1);
            edges.push((lo, hi, centre / df));
            tilt.push(3.0 * (centre / 1000.0).log2());
        }
        Analyser { bands, edges, tilt, reference: REF_FLOOR_DB, levels: vec![0.0; bands], rate }
    }

    fn update(&mut self, mags: &[f32], dt: f32) {
        let mut targets = Vec::with_capacity(self.bands);
        let mut peak = f32::MIN;
        for (i, &(lo, hi, c)) in self.edges.iter().enumerate() {
            let amp = if hi > lo + 1 {
                mags[lo..hi].iter().copied().fold(0.0, f32::max)
            } else {
                // narrower than a bin: interpolate at the band centre
                let k = c.floor() as usize;
                let t = c - k as f32;
                let a = mags.get(k).copied().unwrap_or(0.0);
                let b = mags.get(k + 1).copied().unwrap_or(0.0);
                a + (b - a) * t
            };
            let db = 20.0 * (amp + 1e-9).log10() + self.tilt[i];
            peak = peak.max(db);
            targets.push(db);
        }
        // auto-gain: follow peaks up quickly (0.15 s), come down slowly (6 s)
        let tau = if peak > self.reference { 0.15 } else { 6.0 };
        self.reference += (peak - self.reference) * (1.0 - (-dt / tau).exp());
        self.reference = self.reference.max(REF_FLOOR_DB);
        let base = self.reference - RANGE_DB;
        let up = 1.0 - (-dt / ATTACK_S).exp();
        let down = 1.0 - (-dt / DECAY_S).exp();
        for (l, db) in self.levels.iter_mut().zip(targets) {
            let t = ((db - base) / RANGE_DB * TOP).clamp(0.0, 1.0);
            *l += (t - *l) * if t > *l { up } else { down };
            if *l < 1e-4 {
                *l = 0.0;
            }
        }
    }
}

// ---------------------------------------------------------------- capture

struct Capture {
    client: IAudioClient,
    capture: IAudioClientCapture,
    device_id: String,
    channels: usize,
    rate: f32,
    format: SampleFormat,
}

type IAudioClientCapture = IAudioCaptureClient;

#[derive(Clone, Copy)]
enum SampleFormat {
    F32,
    I16,
    I24,
    I32,
}

unsafe fn default_device_id(e: &IMMDeviceEnumerator) -> Option<String> {
    let d = e.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
    let p = d.GetId().ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as _));
    s
}

unsafe fn open_capture(e: &IMMDeviceEnumerator) -> Option<Capture> {
    let d = e.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
    let device_id = default_device_id(e).unwrap_or_default();
    let client: IAudioClient = d.Activate(CLSCTX_ALL, None).ok()?;
    let fmt = client.GetMixFormat().ok()?;
    let wf = std::ptr::read_unaligned(fmt);
    let channels = wf.nChannels.max(1) as usize;
    let rate = wf.nSamplesPerSec as f32;
    let bits = wf.wBitsPerSample;
    let tag = if wf.wFormatTag as u32 == 0xFFFE && wf.cbSize >= 22 {
        // WAVE_FORMAT_EXTENSIBLE: the subformat GUID's first field is the format tag
        let ext = std::ptr::read_unaligned(fmt as *const WAVEFORMATEXTENSIBLE);
        let sub = std::ptr::addr_of!(ext.SubFormat).read_unaligned();
        sub.data1 as u16
    } else {
        wf.wFormatTag
    };
    let format = match (tag, bits) {
        (3, 32) => Some(SampleFormat::F32),
        (1, 16) => Some(SampleFormat::I16),
        (1, 24) => Some(SampleFormat::I24),
        (1, 32) => Some(SampleFormat::I32),
        _ => None,
    };
    let init = format.and_then(|_| client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, fmt, None).ok());
    CoTaskMemFree(Some(fmt as _));
    init?;
    let capture: IAudioCaptureClient = client.GetService().ok()?;
    client.Start().ok()?;
    #[cfg(test)]
    println!("levels: opened {device_id} {channels} ch {rate} Hz {bits} bit tag {tag}");
    Some(Capture { client, capture, device_id, channels, rate, format: format? })
}

impl Capture {
    /// Appends the available packets (mixed to mono) to `ring`; Err when the device went away.
    unsafe fn drain(&self, ring: &mut Ring) -> windows::core::Result<usize> {
        let mut total = 0;
        loop {
            let n = self.capture.GetNextPacketSize()?;
            if n == 0 {
                return Ok(total);
            }
            let mut data = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            let ch = self.channels;
            let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
            for f in 0..frames as usize {
                let mut sum = 0.0f32;
                if !silent {
                    for c in 0..ch {
                        let i = f * ch + c;
                        sum += match self.format {
                            SampleFormat::F32 => (data as *const f32).add(i).read_unaligned(),
                            SampleFormat::I16 => (data as *const i16).add(i).read_unaligned() as f32 / 32768.0,
                            SampleFormat::I32 => (data as *const i32).add(i).read_unaligned() as f32 / 2147483648.0,
                            SampleFormat::I24 => {
                                let p = data.add(i * 3);
                                let v = (*p as i32) | ((*p.add(1) as i32) << 8) | ((*p.add(2) as i8 as i32) << 16);
                                v as f32 / 8388608.0
                            }
                        };
                    }
                }
                ring.push(if sum.is_finite() { sum / ch as f32 } else { 0.0 });
            }
            self.capture.ReleaseBuffer(frames)?;
            #[cfg(test)]
            CAPTURED.fetch_add(frames as u64, std::sync::atomic::Ordering::Relaxed);
            total += frames as usize;
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

struct Ring {
    buf: Vec<f32>,
    pos: usize,
}

impl Ring {
    fn push(&mut self, v: f32) {
        self.buf[self.pos] = v;
        self.pos = (self.pos + 1) % N;
    }
    fn ordered(&self, out: &mut [f32]) {
        let (a, b) = self.buf.split_at(self.pos);
        out[..b.len()].copy_from_slice(b);
        out[b.len()..].copy_from_slice(a);
    }
}

fn capture_thread() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let enumerator: Option<IMMDeviceEnumerator> = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok() };
    let mut cap: Option<Capture> = None;
    let mut retry_at = Instant::now();
    let mut device_check = Instant::now();
    let mut ring = Ring { buf: vec![0.0; N], pos: 0 };
    let mut fft = Fft::new();
    let mut frame = vec![0.0f32; N];
    let mut mags = Vec::new();
    let mut analysers: HashMap<usize, Analyser> = HashMap::new();
    let mut last_tick = Instant::now();
    let mut last_data = Instant::now();
    let mut rate = 48000.0f32;

    loop {
        std::thread::sleep(Duration::from_millis(8));
        let now = Instant::now();

        // which band counts are still wanted; stop when none
        let wanted: Vec<usize> = {
            let mut g = SHARED.lock().unwrap();
            let s = g.as_mut().unwrap();
            s.wanted.retain(|_, t| now.duration_since(*t) < LINGER);
            s.out.retain(|b, _| s.wanted.contains_key(b));
            if s.wanted.is_empty() {
                s.running = false;
                return;
            }
            s.wanted.keys().copied().collect()
        };

        // (re)open the capture; follow default device changes
        if let Some(e) = &enumerator {
            if cap.is_some() && now >= device_check {
                device_check = now + Duration::from_secs(2);
                let id = unsafe { default_device_id(e) }.unwrap_or_default();
                if cap.as_ref().is_some_and(|c| c.device_id != id) {
                    cap = None;
                }
            }
            if cap.is_none() && now >= retry_at {
                cap = unsafe { open_capture(e) };
                if cap.is_none() {
                    retry_at = now + Duration::from_secs(2);
                }
            }
        }
        if let Some(c) = &cap {
            rate = c.rate;
            match unsafe { c.drain(&mut ring) } {
                Ok(n) if n > 0 => last_data = now,
                Ok(_) => {}
                Err(_) => {
                    cap = None;
                    retry_at = now + Duration::from_millis(500);
                }
            }
        }
        // nothing playing: loopback delivers no packets, which is silence
        if now.duration_since(last_data) > Duration::from_millis(100) {
            let fill = (now.duration_since(last_data).as_secs_f32() * rate) as usize;
            for _ in 0..fill.min(N) {
                ring.push(0.0);
            }
            last_data = now;
        }

        let dt = now.duration_since(last_tick).as_secs_f32();
        if dt < 0.015 {
            continue;
        }
        last_tick = now;
        let dt = dt.min(0.1);
        ring.ordered(&mut frame);
        fft.magnitudes(&frame, &mut mags);
        analysers.retain(|b, a| wanted.contains(b) && a.rate == rate);
        let mut results = Vec::with_capacity(wanted.len());
        for &b in &wanted {
            let a = analysers.entry(b).or_insert_with(|| Analyser::new(b, rate));
            a.update(&mags, dt);
            results.push((b, a.levels.clone()));
        }
        let mut g = SHARED.lock().unwrap();
        if let Some(s) = g.as_mut() {
            for (b, l) in results {
                if s.wanted.contains_key(&b) {
                    s.out.insert(b, l);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_sine() {
        let mut f = Fft::new();
        let k = 100;
        let x: Vec<f32> = (0..N).map(|i| (2.0 * PI * k as f32 * i as f32 / N as f32).sin()).collect();
        let mut m = Vec::new();
        f.magnitudes(&x, &mut m);
        let peak = (0..m.len()).max_by(|&a, &b| m[a].total_cmp(&m[b])).unwrap();
        assert_eq!(peak, k);
        assert!((m[k] - 1.0).abs() < 0.01, "{}", m[k]);
        assert!(m[k + 5] < 1e-3);
    }

    #[test]
    fn synthetic_music_and_silence() {
        let rate = 48000.0;
        let mut f = Fft::new();
        let mut a = Analyser::new(64, rate);
        let mut seed = 1u32;
        let mut mags = Vec::new();
        let mut t = 0usize;
        let mut frame = vec![0.0f32; N];
        for step in 0..400 {
            let loud = step < 200;
            for (i, v) in frame.iter_mut().enumerate() {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = (seed >> 8) as f32 / 16777216.0 - 0.5;
                let s = (t + i) as f32 / rate;
                let x = 0.3 * (2.0 * PI * 60.0 * s).sin() + 0.15 * (2.0 * PI * 440.0 * s).sin() + 0.05 * (2.0 * PI * 3000.0 * s).sin() + 0.05 * noise;
                *v = if loud { x * 0.25 } else { 0.0 };
            }
            t += 800;
            f.magnitudes(&frame, &mut mags);
            a.update(&mags, 1.0 / 60.0);
            if step == 199 {
                let max = a.levels.iter().copied().fold(0.0, f32::max);
                let mean = a.levels.iter().sum::<f32>() / 64.0;
                println!("music: max {max:.2} mean {mean:.2} {:?}", a.levels.iter().map(|v| (v * 100.0) as i32).collect::<Vec<_>>());
                assert!(max > 0.6 && max <= 1.0);
            }
            if step == 230 {
                println!("silence +0.5 s: max {:.3}", a.levels.iter().copied().fold(0.0, f32::max));
            }
        }
        assert!(a.levels.iter().all(|&v| v < 0.01));
    }

    /// Renders a 1 kHz sine at -80 dBFS (inaudible) on the default output and watches the loopback analyser pick it up.
    #[test]
    #[ignore]
    fn live_levels_tone() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let d = e.GetDefaultAudioEndpoint(eRender, eConsole).unwrap();
            let client: IAudioClient = d.Activate(CLSCTX_ALL, None).unwrap();
            let fmt = client.GetMixFormat().unwrap();
            let wf = std::ptr::read_unaligned(fmt);
            let (ch, rate) = (wf.nChannels as usize, wf.nSamplesPerSec as f32);
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 2_000_000, 0, fmt, None).unwrap();
            let size = client.GetBufferSize().unwrap();
            let render: IAudioRenderClient = client.GetService().unwrap();
            client.Start().unwrap();
            let mut t = 0u64;
            let start = Instant::now();
            let mut i = 0;
            while start.elapsed() < Duration::from_secs(4) {
                want(64);
                let free = size - client.GetCurrentPadding().unwrap();
                if free > 0 {
                    let p = render.GetBuffer(free).unwrap() as *mut f32;
                    for f in 0..free as usize {
                        let v = 1e-4 * (2.0 * PI * 1000.0 * t as f32 / rate).sin();
                        t += 1;
                        for c in 0..ch {
                            *p.add(f * ch + c) = v;
                        }
                    }
                    render.ReleaseBuffer(free, 0).unwrap();
                }
                std::thread::sleep(Duration::from_millis(20));
                i += 1;
                if i % 20 == 0 {
                    let l = levels(64);
                    let s: String = l.iter().map(|v| b" .:-=+*#%@"[(v * 9.99).clamp(0.0, 9.0) as usize] as char).collect();
                    println!("64 [{s}] max={:.2}", l.iter().copied().fold(0.0, f32::max));
                }
            }
            client.Stop().unwrap();
            CoTaskMemFree(Some(fmt as _));
        }
    }

    #[test]
    #[ignore]
    fn live_levels() {
        let start = Instant::now();
        let mut i = 0;
        while start.elapsed() < Duration::from_secs(6) {
            want(64);
            want(6);
            std::thread::sleep(Duration::from_millis(50));
            i += 1;
            if i % 10 == 0 {
                let l = levels(64);
                let s: String = l.iter().map(|v| b" .:-=+*#%@"[(v * 9.99).clamp(0.0, 9.0) as usize] as char).collect();
                println!("64 [{s}] max={:.2} | 6 {:?}", l.iter().copied().fold(0.0, f32::max), levels(6).iter().map(|v| (v * 100.0).round() / 100.0).collect::<Vec<_>>());
            }
        }
        std::thread::sleep(Duration::from_millis(1500));
        println!("captured frames: {}", CAPTURED.load(std::sync::atomic::Ordering::Relaxed));
        let running = SHARED.lock().unwrap().as_ref().unwrap().running;
        println!("after stop: running={running} levels={:?}", levels(6));
    }
}
