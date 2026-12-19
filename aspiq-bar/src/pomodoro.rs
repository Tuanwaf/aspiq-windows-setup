// PomodoroTimer (specs/FrameUtilities.md 5.12): focus 25, short 5, long 15 minutes, a long break after 4 sessions.
// State lives in the same pomodoro.ini YASB used, with an absolute end time, so a restart resumes it.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const SESSIONS: u32 = 4;
const AUTO_START_BREAKS: bool = true;
const AUTO_START_FOCUS: bool = false;

#[derive(Clone, Debug)]
pub struct Pomodoro {
    pub phase: String,
    pub running: bool,
    pub ends_at: f64,
    pub remaining: i64,
    pub cycle: u32,
    pub day: String,
    pub sessions: u32,
    pub focus_seconds: u64,
}

fn path() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(r".config\yasb\widgets\FrameUtilities\pomodoro.ini")
}

pub fn now_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

fn today(ms: f64) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    // ms since 1970 -> FILETIME (100 ns since 1601) -> local date
    let ft = ((ms as u64) * 10_000 + 116_444_736_000_000_000) as u64;
    let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    unsafe {
        let _ = FileTimeToSystemTime(&f, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut local);
    }
    format!("{:04}-{:02}-{:02}", local.wYear, local.wMonth, local.wDay)
}

impl Pomodoro {
    pub fn load() -> Pomodoro {
        let text = std::fs::read_to_string(path()).unwrap_or_default();
        let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(&format!("{k}="))).unwrap_or("").trim().to_string();
        Pomodoro {
            phase: Some(get("phase")).filter(|p| ["focus", "short", "long"].contains(&p.as_str())).unwrap_or_else(|| "focus".into()),
            running: get("running") == "true",
            ends_at: get("endsAt").parse().unwrap_or(0.0),
            remaining: get("remaining").parse().unwrap_or(-1),
            cycle: get("cycle").parse().unwrap_or(0),
            day: get("day"),
            sessions: get("sessions").parse().unwrap_or(0),
            focus_seconds: get("focusSeconds").parse().unwrap_or(0),
        }
    }

    fn save(&self) {
        let t = format!(
            "[General]\ncycle={}\nphase={}\nsessions={}\nremaining={}\nendsAt={}\nday={}\nrunning={}\nfocusSeconds={}\n",
            self.cycle, self.phase, self.sessions, self.remaining, self.ends_at, self.day, self.running, self.focus_seconds
        );
        let _ = std::fs::create_dir_all(path().parent().unwrap());
        let _ = std::fs::write(path(), t);
    }

    pub fn duration(&self) -> i64 {
        60 * match self.phase.as_str() {
            "short" => 5,
            "long" => 15,
            _ => 25,
        }
    }

    pub fn seconds_left(&self) -> i64 {
        if self.running {
            (((self.ends_at - now_ms()) / 1000.0).ceil() as i64).max(0)
        } else if self.remaining < 0 {
            self.duration()
        } else {
            self.remaining.min(self.duration())
        }
    }

    pub fn progress(&self) -> f32 {
        let d = self.duration();
        if d > 0 {
            1.0 - self.seconds_left() as f32 / d as f32
        } else {
            0.0
        }
    }

    pub fn started(&self) -> bool {
        self.running || self.remaining >= 0
    }

    fn counts_today(&self) -> bool {
        self.day == today(now_ms())
    }

    pub fn sessions_today(&self) -> u32 {
        if self.counts_today() {
            self.sessions
        } else {
            0
        }
    }

    pub fn focus_seconds_today(&self) -> u64 {
        if self.counts_today() {
            self.focus_seconds
        } else {
            0
        }
    }

    pub fn start(&mut self) {
        self.ends_at = now_ms() + self.seconds_left() as f64 * 1000.0;
        self.running = true;
        self.save();
    }

    pub fn pause(&mut self) {
        self.remaining = self.seconds_left();
        self.running = false;
        self.save();
    }

    pub fn toggle(&mut self) {
        if self.running {
            self.pause()
        } else {
            self.start()
        }
    }

    pub fn reset(&mut self) {
        self.running = false;
        self.remaining = -1;
        self.save();
    }

    fn move_to(&mut self, next: &str, run: bool) {
        self.running = false;
        self.phase = next.into();
        self.remaining = -1;
        if run {
            self.start();
        } else {
            self.save();
        }
    }

    pub fn skip(&mut self) {
        let run = self.running;
        if self.phase == "long" {
            self.cycle = 0;
        }
        let next = if self.phase == "focus" { "short" } else { "focus" };
        self.move_to(next, run);
    }

    /// The ticker: returns (done, next) when a part ended on time (to announce it).
    pub fn tick(&mut self) -> Option<(String, String)> {
        if !self.running {
            return None;
        }
        let now = now_ms();
        if now < self.ends_at {
            return None;
        }
        let on_time = now - self.ends_at < 60_000.0;
        let done = self.phase.clone();
        let next = if done == "focus" {
            self.cycle += 1;
            let today = today(now);
            if self.day != today {
                self.day = today;
                self.sessions = 0;
                self.focus_seconds = 0;
            }
            self.sessions += 1;
            self.focus_seconds += self.duration() as u64;
            if self.cycle >= SESSIONS {
                "long"
            } else {
                "short"
            }
        } else {
            if done == "long" {
                self.cycle = 0;
            }
            "focus"
        };
        let auto = if next == "focus" { AUTO_START_FOCUS } else { AUTO_START_BREAKS };
        self.move_to(next, on_time && auto);
        on_time.then(|| (done, next.to_string()))
    }
}

/// The finished part's toast text: (title, message).
pub fn announcement(done: &str, next: &str) -> (String, String) {
    let title = if done == "focus" { "Focus done" } else { "Break's over" };
    let msg = match next {
        "long" => "Time for a long break, 15 minutes",
        "short" => "Time for a short break, 5 minutes",
        _ => "Time to focus",
    };
    (title.into(), msg.into())
}
