// NotesStore and TodoStore (specs/FrameNotes.md 5): the same notes.json / todo.json files YASB's theme keeps, so
// switching back and forth keeps the data. A file that fails to parse is never overwritten.

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::dates;

fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("ASPIQ_NOTES_DIR") {
        return PathBuf::from(d);
    }
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"YASB\data\ashbornxs.yasbelestia\FrameNotes")
}

fn now_ms() -> f64 {
    crate::pomodoro::now_ms()
}

fn new_uid() -> String {
    let n = now_ms() as u64;
    let r = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0) as u64 ^ (n << 7);
    format!("{}{}", radix36(n), &radix36(r.wrapping_mul(2654435761) % 2_176_782_336 + 2_176_782_336)[1..])
}

fn radix36(mut n: u64) -> String {
    let d = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut v = Vec::new();
    loop {
        v.push(d[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    v.reverse();
    String::from_utf8(v).unwrap()
}

/// Reads a store file: Ok(None) when missing/empty, Err when unreadable JSON (then never saved over).
fn read(name: &str, list: &str) -> Result<Option<Vec<Value>>, ()> {
    let Ok(t) = std::fs::read_to_string(dir().join(name)) else { return Ok(None) };
    let t = t.trim_start_matches('\u{feff}');
    if t.trim().is_empty() {
        return Ok(None);
    }
    let v: Value = serde_json::from_str(t).map_err(|_| ())?;
    v[list].as_array().cloned().map(Some).ok_or(())
}

fn write(name: &str, v: &Value) {
    let _ = std::fs::create_dir_all(dir());
    let tmp = dir().join(format!("{name}.tmp"));
    if std::fs::write(&tmp, serde_json::to_string_pretty(v).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&tmp, dir().join(name));
    }
}

#[derive(Clone, Debug)]
pub struct Note {
    pub uid: String,
    pub text: String,
    pub created: f64,
    pub updated: f64,
    pub pinned: bool,
}

pub struct Notes {
    pub notes: Vec<Note>,
    failed: bool,
}

impl Notes {
    pub fn load() -> Notes {
        match read("notes.json", "notes") {
            Ok(list) => Notes {
                notes: list
                    .unwrap_or_default()
                    .iter()
                    .map(|n| Note {
                        uid: n["uid"].as_str().unwrap_or("").into(),
                        text: n["text"].as_str().unwrap_or("").into(),
                        created: n["created"].as_f64().unwrap_or(0.0),
                        updated: n["updated"].as_f64().unwrap_or(0.0),
                        pinned: n["pinned"].as_bool().unwrap_or(false),
                    })
                    .collect(),
                failed: false,
            },
            Err(()) => Notes { notes: Vec::new(), failed: true },
        }
    }

    fn save(&self) {
        if self.failed {
            return;
        }
        let list: Vec<Value> = self.notes.iter().map(|n| json!({ "uid": n.uid, "text": n.text, "created": n.created, "updated": n.updated, "pinned": n.pinned })).collect();
        write("notes.json", &json!({ "version": 1, "notes": list }));
    }

    fn pinned_count(&self) -> usize {
        self.notes.iter().filter(|n| n.pinned).count()
    }

    pub fn add(&mut self, text: &str) {
        let t = now_ms();
        let at = self.pinned_count();
        self.notes.insert(at, Note { uid: new_uid(), text: text.into(), created: t, updated: t, pinned: false });
        self.save();
    }

    pub fn update(&mut self, uid: &str, text: &str) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.uid == uid) {
            if n.text != text {
                n.text = text.into();
                n.updated = now_ms();
                self.save();
            }
        }
    }

    pub fn remove(&mut self, uid: &str) {
        self.notes.retain(|n| n.uid != uid);
        self.save();
    }

    pub fn toggle_pin(&mut self, uid: &str) {
        let Some(i) = self.notes.iter().position(|n| n.uid == uid) else { return };
        let mut n = self.notes.remove(i);
        n.pinned = !n.pinned;
        let at = if n.pinned { 0 } else { self.pinned_count() };
        self.notes.insert(at, n);
        self.save();
    }
}

#[derive(Clone, Debug)]
pub struct Task {
    pub uid: String,
    pub text: String,
    pub done: bool,
    pub due: String,
    pub priority: u32,
    pub created: f64,
    pub reminded: String,
}

pub const GROUPS: [&str; 4] = ["overdue", "today", "upcoming", "none"];

pub fn group_of(due: &str) -> &'static str {
    let today = dates::key(dates::today());
    if due.is_empty() {
        "none"
    } else if due < today.as_str() {
        "overdue"
    } else if due == today {
        "today"
    } else {
        "upcoming"
    }
}

fn rank(due: &str) -> usize {
    let g = group_of(due);
    GROUPS.iter().position(|x| *x == g).unwrap_or(3)
}

pub struct Todo {
    pub tasks: Vec<Task>,
    failed: bool,
    day: i64,
}

impl Todo {
    pub fn load() -> Todo {
        let mut t = match read("todo.json", "tasks") {
            Ok(list) => Todo {
                tasks: list
                    .unwrap_or_default()
                    .iter()
                    .map(|n| Task {
                        uid: n["uid"].as_str().unwrap_or("").into(),
                        text: n["text"].as_str().unwrap_or("").into(),
                        done: n["done"].as_bool().unwrap_or(false),
                        due: n["due"].as_str().unwrap_or("").into(),
                        priority: n["priority"].as_u64().unwrap_or(0).min(2) as u32,
                        created: n["created"].as_f64().unwrap_or(0.0),
                        reminded: n["reminded"].as_str().unwrap_or("").into(),
                    })
                    .collect(),
                failed: false,
                day: dates::today(),
            },
            Err(()) => Todo { tasks: Vec::new(), failed: true, day: dates::today() },
        };
        t.regroup();
        t
    }

    fn save(&self) {
        if self.failed {
            return;
        }
        let list: Vec<Value> = self
            .tasks
            .iter()
            .map(|t| json!({ "uid": t.uid, "text": t.text, "done": t.done, "due": t.due, "priority": t.priority, "created": t.created, "reminded": t.reminded }))
            .collect();
        write("todo.json", &json!({ "version": 1, "tasks": list }));
    }

    /// Open tasks by group, newest first inside a group (stable sort keeps "moved to the top" rows on top only
    /// until the next regroup, as in the theme).
    fn regroup(&mut self) {
        let (mut open, done): (Vec<Task>, Vec<Task>) = self.tasks.drain(..).partition(|t| !t.done);
        open.sort_by(|a, b| rank(&a.due).cmp(&rank(&b.due)).then(b.created.partial_cmp(&a.created).unwrap_or(std::cmp::Ordering::Equal)));
        self.tasks = open;
        self.tasks.extend(done);
    }

    /// Where an open task goes: after lower-ranked groups, at its group's top or by creation time.
    fn insert_open(&mut self, t: Task, top: bool) {
        let r = rank(&t.due);
        let at = self
            .tasks
            .iter()
            .position(|o| o.done || rank(&o.due) > r || (rank(&o.due) == r && (top || o.created < t.created)))
            .unwrap_or(self.tasks.len());
        self.tasks.insert(at, t);
    }

    pub fn open(&self) -> Vec<&Task> {
        self.tasks.iter().filter(|t| !t.done).collect()
    }

    pub fn done(&self) -> Vec<&Task> {
        self.tasks.iter().filter(|t| t.done).collect()
    }

    pub fn add(&mut self, text: &str) {
        let today = dates::key(dates::today());
        let t = Task { uid: new_uid(), text: text.into(), done: false, due: String::new(), priority: 0, created: now_ms(), reminded: today };
        self.insert_open(t, false);
        self.save();
    }

    fn take(&mut self, uid: &str) -> Option<Task> {
        let i = self.tasks.iter().position(|t| t.uid == uid)?;
        Some(self.tasks.remove(i))
    }

    pub fn set_done(&mut self, uid: &str, done: bool) {
        let Some(mut t) = self.take(uid) else { return };
        t.done = done;
        if done {
            self.tasks.push(t);
        } else {
            self.insert_open(t, true);
        }
        self.save();
    }

    pub fn set_text(&mut self, uid: &str, text: &str) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.uid == uid) {
            t.text = text.into();
            self.save();
        }
    }

    pub fn set_due(&mut self, uid: &str, due: &str) {
        let Some(mut t) = self.take(uid) else { return };
        t.due = due.into();
        t.reminded = dates::key(dates::today());
        if t.done {
            self.tasks.push(t);
        } else {
            self.insert_open(t, false);
        }
        self.save();
    }

    pub fn cycle_priority(&mut self, uid: &str) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.uid == uid) {
            t.priority = (t.priority + 1) % 3;
            self.save();
        }
    }

    pub fn remove(&mut self, uid: &str) {
        self.tasks.retain(|t| t.uid != uid);
        self.save();
    }

    pub fn clear_done(&mut self) {
        self.tasks.retain(|t| !t.done);
        self.save();
    }

    /// The minute clock: regroup on a new day, then remind once a day of tasks due today or tomorrow.
    /// Returns the toast (title, text) to show.
    pub fn tick(&mut self) -> Option<(String, String)> {
        let today = dates::today();
        if today != self.day {
            self.day = today;
            self.regroup();
        }
        let (tk, tm) = (dates::key(today), dates::key(today + 1));
        let mut due_today = Vec::new();
        let mut due_tomorrow = Vec::new();
        for t in self.tasks.iter_mut().filter(|t| !t.done && t.reminded != tk) {
            if t.due == tk {
                due_today.push((t.priority, t.text.clone()));
                t.reminded = tk.clone();
            } else if t.due == tm {
                due_tomorrow.push((t.priority, t.text.clone()));
                t.reminded = tk.clone();
            }
        }
        if due_today.is_empty() && due_tomorrow.is_empty() {
            return None;
        }
        self.save();
        let names = |mut v: Vec<(u32, String)>| -> Vec<String> {
            v.sort_by(|a, b| b.0.cmp(&a.0));
            v.into_iter().map(|x| x.1).collect()
        };
        let lines = |v: &[String]| -> String {
            if v.len() <= 4 {
                v.join("\n")
            } else {
                format!("{}\nand {} more", v[..3].join("\n"), v.len() - 3)
            }
        };
        let (a, b) = (names(due_today), names(due_tomorrow));
        Some(match (a.is_empty(), b.is_empty()) {
            (false, true) => (if a.len() == 1 { "Due today".into() } else { format!("{} tasks due today", a.len()) }, lines(&a)),
            (true, false) => (if b.len() == 1 { "Due tomorrow".into() } else { format!("{} tasks due tomorrow", b.len()) }, lines(&b)),
            _ => ("Due today and tomorrow".into(), format!("Today: {}\nTomorrow: {}", a.join(", "), b.join(", "))),
        })
    }
}
