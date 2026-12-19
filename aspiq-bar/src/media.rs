// The current media session (specs/FrameDashboard.md 8, FrameDashboard-Media.md 6), from WinRT's
// GlobalSystemMediaTransportControlsSessionManager (GSMTC). One MTA worker thread owns the manager and the current
// session; WinRT event handlers and the public commands only post messages to it. The worker refreshes a shared
// snapshot that get() clones and wakes the UI thread (crate::host::notify) on every change.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{Interface, IUnknown, HSTRING, PCWSTR, PWSTR};
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Media::Control::*;
use windows::Media::MediaPlaybackAutoRepeatMode;
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Repeat {
    #[default]
    None,
    Track,
    List,
}

#[derive(Clone, Default, Debug)]
pub struct Media {
    pub available: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// seconds
    pub duration: f64,
    pub can_seek: bool,
    pub can_play_pause: bool,
    pub can_previous: bool,
    pub can_next: bool,
    pub can_shuffle: bool,
    pub can_repeat: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// display name of the source app (e.g. "Spotify")
    pub app_name: String,
    /// its process exe name, e.g. "Spotify.exe" (may be empty)
    pub process: String,
    /// encoded cover image bytes (PNG/JPEG…), None if none
    pub art: Option<Arc<Vec<u8>>>,
    /// changes whenever art changes
    pub art_rev: u64,
}

enum Msg {
    Session,
    Props,
    Playback,
    Timeline,
    Poll,
    Cmd(Cmd),
}

enum Cmd {
    PlayPause,
    Previous,
    Next,
    Seek(f64),
    Shuffle,
    Repeat,
}

static STATE: Mutex<Option<Media>> = Mutex::new(None);
/// (position seconds, now_ms when it was valid)
static POS: Mutex<(f64, u64)> = Mutex::new((0.0, 0));
static FAST: AtomicBool = AtomicBool::new(false);
static TX: OnceLock<Sender<Msg>> = OnceLock::new();

fn now_ms() -> u64 {
    crate::pomodoro::now_ms() as u64
}

fn send(m: Msg) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(m);
    }
}

/// Starts listening (idempotent). Changes call crate::host::notify().
pub fn start() {
    TX.get_or_init(|| {
        let (tx, rx) = channel();
        let t2 = tx.clone();
        let _ = std::thread::Builder::new().name("media".into()).spawn(move || worker(t2, rx));
        tx
    });
}

/// Position updates every second while true, every 30 s otherwise.
pub fn set_fast(fast: bool) {
    if FAST.swap(fast, Ordering::SeqCst) != fast && fast {
        send(Msg::Poll);
    }
}

pub fn get() -> Media {
    STATE.lock().unwrap().clone().unwrap_or_default()
}

/// The last reported position in seconds and when it was reported (crate::pomodoro::now_ms() clock).
pub fn position() -> (f64, u64) {
    *POS.lock().unwrap()
}

pub fn play_pause() {
    send(Msg::Cmd(Cmd::PlayPause));
}
pub fn previous() {
    send(Msg::Cmd(Cmd::Previous));
}
pub fn next() {
    send(Msg::Cmd(Cmd::Next));
}
pub fn seek(seconds: f64) {
    send(Msg::Cmd(Cmd::Seek(seconds)));
}
pub fn toggle_shuffle() {
    send(Msg::Cmd(Cmd::Shuffle));
}
pub fn cycle_repeat() {
    send(Msg::Cmd(Cmd::Repeat));
}

// ---------------------------------------------------------------- worker

type Session = GlobalSystemMediaTransportControlsSession;

struct Current {
    session: Session,
    aumid: String,
    tokens: [EventRegistrationToken; 3],
}

struct Worker {
    tx: Sender<Msg>,
    manager: GlobalSystemMediaTransportControlsSessionManager,
    cur: Option<Current>,
    m: Media,
    /// (title, artist, album) the art belongs to
    art_key: (String, String, String),
    art_retries: u32,
    art_retry_at: Option<Instant>,
    names: HashMap<String, (String, String)>,
}

fn worker(tx: Sender<Msg>, rx: Receiver<Msg>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    // the manager (retried: the service may not be up yet right after login)
    let manager = loop {
        match GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|op| op.get()) {
            Ok(m) => break m,
            Err(_) => std::thread::sleep(Duration::from_secs(5)),
        }
    };
    let _ = [
        manager.CurrentSessionChanged(&TypedEventHandler::new({
            let tx = tx.clone();
            move |_, _| {
                let _ = tx.send(Msg::Session);
                Ok(())
            }
        })),
        manager.SessionsChanged(&TypedEventHandler::new({
            let tx = tx.clone();
            move |_, _| {
                let _ = tx.send(Msg::Session);
                Ok(())
            }
        })),
    ];
    let mut w = Worker {
        tx,
        manager,
        cur: None,
        m: Media::default(),
        art_key: Default::default(),
        art_retries: 0,
        art_retry_at: None,
        names: HashMap::new(),
    };
    w.session_changed();
    let mut last_poll = Instant::now();
    loop {
        let interval = Duration::from_secs(if FAST.load(Ordering::SeqCst) { 1 } else { 30 });
        let now = Instant::now();
        let mut due = last_poll + interval;
        if let Some(r) = w.art_retry_at {
            due = due.min(r);
        }
        let msg = match rx.recv_timeout(due.saturating_duration_since(now)) {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        match msg {
            Some(Msg::Session) => w.session_changed(),
            Some(Msg::Props) => {
                w.props();
                w.publish();
            }
            Some(Msg::Playback) => {
                w.playback();
                w.timeline(true);
                w.publish();
            }
            Some(Msg::Timeline) => {
                w.timeline(true);
                w.publish();
            }
            Some(Msg::Poll) => {
                last_poll = Instant::now();
                w.timeline(false);
            }
            Some(Msg::Cmd(c)) => w.command(c),
            None => {}
        }
        let now = Instant::now();
        if w.art_retry_at.is_some_and(|r| r <= now) {
            w.art_retry_at = None;
            if w.fetch_art() {
                w.publish();
            }
        }
        if now >= last_poll + interval {
            last_poll = now;
            w.timeline(false);
        }
    }
}

fn same(a: &Session, b: &Session) -> bool {
    match (a.cast::<IUnknown>(), b.cast::<IUnknown>()) {
        (Ok(a), Ok(b)) => a.as_raw() == b.as_raw(),
        _ => false,
    }
}

impl Worker {
    fn publish(&self) {
        *STATE.lock().unwrap() = Some(self.m.clone());
        crate::host::notify();
    }

    fn session_changed(&mut self) {
        let s = self.manager.GetCurrentSession().ok();
        if let (Some(s), Some(c)) = (&s, &self.cur) {
            if same(s, &c.session) {
                return;
            }
        }
        if let Some(c) = self.cur.take() {
            let _ = c.session.RemoveMediaPropertiesChanged(c.tokens[0]);
            let _ = c.session.RemovePlaybackInfoChanged(c.tokens[1]);
            let _ = c.session.RemoveTimelinePropertiesChanged(c.tokens[2]);
        }
        let rev = self.m.art_rev + self.m.art.is_some() as u64;
        self.m = Media { art_rev: rev, ..Default::default() };
        self.art_key = Default::default();
        self.art_retries = 0;
        self.art_retry_at = None;
        *POS.lock().unwrap() = (0.0, now_ms());
        if let Some(s) = s {
            let t0 = s.MediaPropertiesChanged(&TypedEventHandler::new(h(|| Msg::Props, &self.tx))).unwrap_or_default();
            let t1 = s.PlaybackInfoChanged(&TypedEventHandler::new(h(|| Msg::Playback, &self.tx))).unwrap_or_default();
            let t2 = s.TimelinePropertiesChanged(&TypedEventHandler::new(h(|| Msg::Timeline, &self.tx))).unwrap_or_default();
            let aumid = s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
            self.cur = Some(Current { session: s, aumid: aumid.clone(), tokens: [t0, t1, t2] });
            self.m.available = true;
            let (name, process) = self.names.entry(aumid.clone()).or_insert_with(|| app_identity(&aumid)).clone();
            self.m.app_name = name;
            self.m.process = process;
            self.props();
            self.playback();
            self.timeline(true);
        }
        self.publish();
    }

    fn props(&mut self) {
        let Some(c) = &self.cur else { return };
        let Ok(p) = c.session.TryGetMediaPropertiesAsync().and_then(|op| op.get()) else { return };
        self.m.title = p.Title().map(|s| s.to_string()).unwrap_or_default();
        self.m.artist = p.Artist().map(|s| s.to_string()).unwrap_or_default();
        self.m.album = p.AlbumTitle().map(|s| s.to_string()).unwrap_or_default();
        let key = (self.m.title.clone(), self.m.artist.clone(), self.m.album.clone());
        if key != self.art_key {
            self.art_key = key;
            self.art_retries = 0;
        }
        let bytes = read_thumbnail(&p);
        self.set_art(bytes);
    }

    /// Reads the thumbnail; true if the art changed. Schedules retries while it's missing after a track change.
    fn fetch_art(&mut self) -> bool {
        let Some(c) = &self.cur else { return false };
        let bytes = c.session.TryGetMediaPropertiesAsync().and_then(|op| op.get()).ok().and_then(|p| read_thumbnail(&p));
        self.set_art(bytes)
    }

    fn set_art(&mut self, bytes: Option<Vec<u8>>) -> bool {
        let changed = match (&bytes, &self.m.art) {
            (Some(b), Some(a)) => **a != *b,
            (None, None) => false,
            _ => true,
        };
        if bytes.is_none() && self.art_retries < 5 {
            self.art_retries += 1;
            self.art_retry_at = Some(Instant::now() + Duration::from_secs(1));
        } else if bytes.is_some() {
            self.art_retry_at = None;
        }
        if changed {
            self.m.art = bytes.map(Arc::new);
            self.m.art_rev += 1;
        }
        changed
    }

    fn playback(&mut self) {
        let Some(c) = &self.cur else { return };
        let Ok(i) = c.session.GetPlaybackInfo() else { return };
        self.m.playing = i.PlaybackStatus().is_ok_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
        if let Ok(k) = i.Controls() {
            self.m.can_play_pause = k.IsPlayPauseToggleEnabled().unwrap_or(false);
            self.m.can_previous = k.IsPreviousEnabled().unwrap_or(false);
            self.m.can_next = k.IsNextEnabled().unwrap_or(false);
            self.m.can_seek = k.IsPlaybackPositionEnabled().unwrap_or(false);
            self.m.can_shuffle = k.IsShuffleEnabled().unwrap_or(false);
            self.m.can_repeat = k.IsRepeatEnabled().unwrap_or(false);
        }
        self.m.shuffle = i.IsShuffleActive().and_then(|r| r.Value()).unwrap_or(false);
        self.m.repeat = match i.AutoRepeatMode().and_then(|r| r.Value()) {
            Ok(MediaPlaybackAutoRepeatMode::Track) => Repeat::Track,
            Ok(MediaPlaybackAutoRepeatMode::List) => Repeat::List,
            _ => Repeat::None,
        };
    }

    /// Re-reads the timeline. `event`: publish anyway (the caller does); otherwise publish only on a real change.
    fn timeline(&mut self, event: bool) {
        let Some(c) = &self.cur else { return };
        let Ok(t) = c.session.GetTimelineProperties() else { return };
        let start = t.StartTime().map(|s| s.Duration).unwrap_or(0);
        let end = t.EndTime().map(|s| s.Duration).unwrap_or(0);
        let pos = t.Position().map(|s| s.Duration).unwrap_or(0);
        let duration = ((end - start) as f64 / 1e7).max(0.0);
        let mut p = ((pos - start) as f64 / 1e7).max(0.0);
        let now = now_ms();
        if self.m.playing {
            // extrapolate from when the app reported it
            if let Ok(u) = t.LastUpdatedTime() {
                let at = (u.UniversalTime - 116_444_736_000_000_000) / 10_000;
                if u.UniversalTime > 0 && at > 0 && (at as u64) <= now {
                    p += (now - at as u64) as f64 / 1000.0;
                }
            }
        }
        if duration > 0.0 {
            p = p.min(duration);
        }
        let duration_changed = (duration - self.m.duration).abs() > 0.01;
        self.m.duration = duration;
        let mut cur = POS.lock().unwrap();
        // where the UI thinks we are now
        let predicted = if self.m.playing { cur.0 + now.saturating_sub(cur.1) as f64 / 1000.0 } else { cur.0 };
        *cur = (p, now);
        drop(cur);
        if !event && (duration_changed || (predicted - p).abs() > 0.5) {
            self.publish();
        }
    }

    fn command(&mut self, cmd: Cmd) {
        let Some(c) = &self.cur else { return };
        let s = &c.session;
        // fire and forget: the session's change events report the outcome
        let _ = match cmd {
            Cmd::PlayPause => s.TryTogglePlayPauseAsync().map(drop),
            Cmd::Previous => s.TrySkipPreviousAsync().map(drop),
            Cmd::Next => s.TrySkipNextAsync().map(drop),
            Cmd::Seek(secs) => {
                let r = s.TryChangePlaybackPositionAsync((secs.max(0.0) * 1e7) as i64).map(drop);
                *POS.lock().unwrap() = (secs.max(0.0), now_ms());
                crate::host::notify();
                r
            }
            Cmd::Shuffle => s.TryChangeShuffleActiveAsync(!self.m.shuffle).map(drop),
            Cmd::Repeat => s
                .TryChangeAutoRepeatModeAsync(match self.m.repeat {
                    Repeat::None => MediaPlaybackAutoRepeatMode::List,
                    Repeat::List => MediaPlaybackAutoRepeatMode::Track,
                    Repeat::Track => MediaPlaybackAutoRepeatMode::None,
                })
                .map(drop),
        };
    }
}

fn read_thumbnail(p: &GlobalSystemMediaTransportControlsSessionMediaProperties) -> Option<Vec<u8>> {
    let r = p.Thumbnail().ok()?;
    let stream = r.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()? as u32;
    if size == 0 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let mut out = Vec::with_capacity(size as usize);
    while out.len() < size as usize {
        let n = reader.LoadAsync(size - out.len() as u32).ok()?.get().ok()?;
        if n == 0 {
            break;
        }
        let mut buf = vec![0u8; n as usize];
        reader.ReadBytes(&mut buf).ok()?;
        out.extend_from_slice(&buf);
    }
    let _ = stream.Close();
    (!out.is_empty()).then_some(out)
}

// ---------------------------------------------------------------- app name and process

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(p: &[u16]) -> String {
    let n = p.iter().position(|&c| c == 0).unwrap_or(p.len());
    String::from_utf16_lossy(&p[..n])
}

/// (display name, process exe name) for a SourceAppUserModelId.
fn app_identity(aumid: &str) -> (String, String) {
    if aumid.is_empty() {
        return (String::new(), String::new());
    }
    let procs = processes();
    let exe_like = aumid.to_ascii_lowercase().ends_with(".exe");
    let process = if exe_like {
        let base = aumid.rsplit(['\\', '/']).next().unwrap_or(aumid);
        procs.iter().find(|p| p.1.eq_ignore_ascii_case(base)).map(|p| p.1.clone()).unwrap_or_else(|| base.to_string())
    } else if let Some((family, app)) = aumid.split_once('!') {
        let mine: Vec<&(u32, String)> = procs.iter().filter(|p| package_family(p.0).is_some_and(|f| f.eq_ignore_ascii_case(family))).collect();
        let stem = |p: &&(u32, String)| p.1.len() > 4 && p.1[..p.1.len() - 4].eq_ignore_ascii_case(app);
        mine.iter().copied().find(stem).or(mine.first().copied()).map(|p| p.1.clone()).unwrap_or_default()
    } else {
        // e.g. "Chrome", "MSEdge": a running exe with that stem
        procs
            .iter()
            .find(|p| p.1.len() > 4 && p.1[..p.1.len() - 4].eq_ignore_ascii_case(aumid))
            .map(|p| p.1.clone())
            .unwrap_or_default()
    };
    let mut name = if exe_like { None } else { shell_name(aumid) };
    if name.is_none() && !process.is_empty() {
        let path = procs.iter().find(|p| p.1 == process).and_then(|p| image_path(p.0));
        name = path.and_then(|p| file_description(&p));
    }
    let name = name.unwrap_or_else(|| {
        if exe_like || !process.is_empty() {
            let exe = if exe_like { aumid.rsplit(['\\', '/']).next().unwrap_or(aumid) } else { &process };
            exe[..exe.len().saturating_sub(4)].to_string()
        } else {
            aumid.to_string()
        }
    });
    (name, process)
}

fn shell_name(aumid: &str) -> Option<String> {
    use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};
    unsafe {
        let path = HSTRING::from(format!("shell:AppsFolder\\{aumid}"));
        let item: IShellItem = SHCreateItemFromParsingName(&path, None).ok()?;
        let p = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case(aumid))
    }
}

/// (pid, exe name) of every running process
fn processes() -> Vec<(u32, String)> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            out.push((e.th32ProcessID, from_wide(&e.szExeFile)));
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

fn open(pid: u32) -> Option<HANDLE> {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok() }
}

fn package_family(pid: u32) -> Option<String> {
    use windows::Win32::Storage::Packaging::Appx::GetPackageFamilyName;
    let h = open(pid)?;
    unsafe {
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        let r = GetPackageFamilyName(h, &mut len, PWSTR(buf.as_mut_ptr()));
        let _ = CloseHandle(h);
        (r.0 == 0).then(|| from_wide(&buf))
    }
}

fn image_path(pid: u32) -> Option<String> {
    use windows::Win32::System::Threading::{QueryFullProcessImageNameW, PROCESS_NAME_WIN32};
    let h = open(pid)?;
    unsafe {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        r.ok().map(|_| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn file_description(path: &str) -> Option<String> {
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    unsafe {
        let p = wide(path);
        let size = GetFileVersionInfoSizeW(PCWSTR(p.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(p.as_ptr()), 0, size, data.as_mut_ptr() as _).ok()?;
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        let mut langs = vec![(0x0409u16, 0x04B0u16)];
        let q = wide("\\VarFileInfo\\Translation");
        if VerQueryValueW(data.as_ptr() as _, PCWSTR(q.as_ptr()), &mut ptr, &mut len).as_bool() && len >= 4 {
            let t = std::slice::from_raw_parts(ptr as *const u16, len as usize / 2);
            langs = t.chunks(2).map(|c| (c[0], c[1])).chain(langs).collect();
        }
        for (lang, cp) in langs {
            let q = wide(&format!("\\StringFileInfo\\{lang:04x}{cp:04x}\\FileDescription"));
            if VerQueryValueW(data.as_ptr() as _, PCWSTR(q.as_ptr()), &mut ptr, &mut len).as_bool() && len > 0 {
                let s = from_wide(std::slice::from_raw_parts(ptr as *const u16, len as usize)).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore]
    fn live_media() {
        super::start();
        super::set_fast(true);
        for i in 0..22 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let m = super::get();
            let (p, at) = super::position();
            println!(
                "[{i}] avail={} title={:?} artist={:?} album={:?} playing={} dur={:.1} pos={:.2}@{} app={:?} proc={:?} art={:?} rev={} seek={} pp={} prev={} next={} shuf={}/{} rep={}/{:?}",
                m.available, m.title, m.artist, m.album, m.playing, m.duration, p, at, m.app_name, m.process,
                m.art.as_ref().map(|a| a.len()), m.art_rev, m.can_seek, m.can_play_pause, m.can_previous, m.can_next,
                m.can_shuffle, m.shuffle, m.can_repeat, m.repeat
            );
        }
    }

    #[test]
    #[ignore]
    fn app_names() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        for id in ["Spotify.exe", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic", "MSEdge", "Chrome", "308046B0AF4A39CB", "explorer.exe"] {
            println!("{id:?} -> {:?}", super::app_identity(id));
        }
    }
}

/// An event handler that posts `m()` to the worker.
fn h<A>(m: fn() -> Msg, tx: &Sender<Msg>) -> impl FnMut(&Option<Session>, &Option<A>) -> windows::core::Result<()> + Send + 'static {
    let tx = tx.clone();
    move |_, _| {
        let _ = tx.send(m());
        Ok(())
    }
}
