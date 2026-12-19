// whkdrc reading, ported from the theme's whkdrc.js (amnweb's WHKD Hotkeys addon): the hotkeys with their section
// titles, and the first thing whkd can't read. Only the reading half: the bar never writes whkdrc.

use std::collections::HashSet;

fn known() -> HashSet<String> {
    let mut k: HashSet<String> = [
        "back", "tab", "clear", "return", "shift", "ctrl", "alt", "pause", "capital", "escape", "space", "prior", "next",
        "end", "home", "left", "up", "right", "down", "select", "print", "execute", "snapshot", "insert", "delete", "help",
        "win", "rwin", "apps", "sleep", "multiply", "add", "separator", "subtract", "decimal", "divide", "numlock",
        "scroll", "lshift", "rshift", "lctrl", "rctrl", "lalt", "ralt", "browser_back", "browser_forward",
        "browser_refresh", "browser_stop", "browser_search", "browser_favorites", "browser_home", "volume_mute",
        "volume_down", "volume_up", "media_next_track", "media_prev_track", "media_stop", "media_play_pause",
        "launch_mail", "launch_media_select", "launch_app1", "launch_app2", "oem_1", "oem_plus", "oem_comma",
        "oem_minus", "oem_period", "oem_2", "oem_3", "oem_4", "oem_5", "oem_6", "oem_7", "oem_8", "oem_102", "attn",
        "crsel", "exsel", "play", "zoom", "pa1", "oem_clear",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for i in 0..10 {
        k.insert(i.to_string());
        k.insert(format!("numpad{i}"));
    }
    for c in 'a'..='z' {
        k.insert(c.to_string());
    }
    for i in 1..=24 {
        k.insert(format!("f{i}"));
    }
    k
}

pub fn key_name(key: &str) -> String {
    let mut n = key.to_lowercase();
    while let Some(rest) = n.strip_prefix("vk_") {
        n = rest.to_string();
    }
    match n.as_str() {
        "control" => "ctrl".into(),
        "menu" => "alt".into(),
        "lwin" => "win".into(),
        "lcontrol" => "lctrl".into(),
        "rcontrol" => "rctrl".into(),
        "lmenu" => "lalt".into(),
        "rmenu" => "ralt".into(),
        _ => n,
    }
}

/// The keycap text for a key.
pub fn key_label(key: &str) -> String {
    let n = key_name(key);
    let fixed = match n.as_str() {
        "escape" => "Esc",
        "capital" => "Caps",
        "prior" => "PgUp",
        "next" => "PgDn",
        "snapshot" => "PrtSc",
        "return" => "Enter",
        "back" => "Backspace",
        "oem_1" => ";",
        "oem_2" => "/",
        "oem_3" => "`",
        "oem_4" => "[",
        "oem_5" => "\\",
        "oem_6" => "]",
        "oem_7" => "'",
        "oem_102" => "\\",
        "oem_plus" => "+",
        "oem_minus" => "-",
        "oem_comma" => ",",
        "oem_period" => ".",
        "left" => "←",
        "up" => "↑",
        "right" => "→",
        "down" => "↓",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.into();
    }
    if n.chars().count() == 1 {
        return n.to_uppercase();
    }
    let mut c = n.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().replace('_', " "),
        None => String::new(),
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// HOTKEY = ^\s*(\w+(?:\s*\+\s*\w+)*)\s*([:\[])\s*(.*)$  -> (keys text, ':' or '[', rest)
fn match_hotkey(line: &str) -> Option<(String, char, String)> {
    let s = line.trim_start();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let word = |i: &mut usize| {
        let st = *i;
        while *i < chars.len() && is_word(chars[*i]) {
            *i += 1;
        }
        *i > st
    };
    if !word(&mut i) {
        return None;
    }
    loop {
        let save = i;
        let mut j = i;
        while j < chars.len() && chars[j].is_whitespace() {
            j += 1;
        }
        if j < chars.len() && chars[j] == '+' {
            j += 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let mut k = j;
            if word(&mut k) {
                i = k;
                continue;
            }
        }
        i = save;
        break;
    }
    let keys: String = chars[..i].iter().collect();
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    let sep = *chars.get(i)?;
    if sep != ':' && sep != '[' {
        return None;
    }
    let rest: String = chars[i + 1..].iter().collect::<String>().trim_start().to_string();
    Some((keys, sep, rest))
}

/// APP_COMMAND = ^\s*([A-Za-z_]\w*(?:\s+[A-Za-z_]\w*)*)\s*:\s*(.*)$
fn match_app(line: &str) -> Option<(String, String)> {
    let (head, rest) = line.split_once(':')?;
    let head = head.trim();
    let ok = !head.is_empty()
        && head.split_whitespace().all(|w| w.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && w.chars().all(is_word));
    ok.then(|| (head.split_whitespace().collect::<Vec<_>>().join(" "), rest.trim_start().to_string()))
}

fn split_keys(t: &str) -> Vec<String> {
    t.split('+').map(|k| k.trim().to_string()).collect()
}

fn without_comment(t: &str) -> String {
    match t.find('#') {
        Some(i) => t[..i].trim().to_string(),
        None => t.trim().to_string(),
    }
}

fn comment_of(line: &str) -> String {
    match line.find('#') {
        Some(i) => line[i..].to_string(),
        None => String::new(),
    }
}

#[derive(Clone, Debug)]
pub struct Command {
    pub app: String,
    pub command: String,
}

#[derive(Clone, Debug)]
pub struct Hotkey {
    pub keys: Vec<String>,
    pub section: usize,
    pub block: bool,
    pub start: usize,
    pub commands: Vec<Command>,
}

#[derive(Clone, Debug)]
pub enum Problem {
    Shell,
    None,
    Key { line: usize, key: String },
    Line { line: usize },
}

pub struct File {
    pub lines: Vec<String>,
    pub shell: String,
    pub sections: Vec<String>,
    pub hotkeys: Vec<Hotkey>,
    pub problem: Option<Problem>,
}

fn trim_set(s: &str, set: &[char]) -> String {
    s.trim_matches(|c: char| set.contains(&c) || c.is_whitespace()).to_string()
}

pub fn parse(text: &str) -> File {
    let known = known();
    let is_key = |k: &str| known.contains(&key_name(k));
    let lines: Vec<String> = text.replace("\r\n", "\n").split('\n').map(str::to_string).collect();
    let mut file = File { lines: lines.clone(), shell: String::new(), sections: vec![String::new()], hotkeys: Vec::new(), problem: None };
    let mut title: Option<String> = None;
    let mut in_block_comment = false;
    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }
        if trimmed.starts_with('#') {
            let comment = trim_set(trimmed, &['#']);
            let off = match_hotkey(&comment);
            if in_block_comment {
                in_block_comment = !comment.starts_with(']');
            } else if off.as_ref().is_some_and(|(k, _, _)| split_keys(k).iter().all(|k| is_key(k))) {
                in_block_comment = off.unwrap().1 == '[';
            } else {
                let name = trim_set(&comment, &['-', '=', '*', '~']);
                if !name.is_empty() {
                    title = Some(name);
                }
            }
            i += 1;
            continue;
        }
        in_block_comment = false;
        if file.hotkeys.is_empty() && trimmed.starts_with('.') {
            let (dir, value) = trimmed[1..].split_once(char::is_whitespace).unwrap_or((&trimmed[1..], ""));
            if matches!(dir, "shell" | "pause" | "pause_hook") {
                if dir == "shell" {
                    file.shell = without_comment(value);
                }
                title = None;
                i += 1;
                continue;
            }
        }
        let m = match_hotkey(line);
        let block = m.as_ref().is_some_and(|m| m.1 == '[');
        let previous_plain = file.hotkeys.last().is_some_and(|h| !h.block);
        let mut hk = Hotkey { keys: Vec::new(), section: 0, block, start: i, commands: Vec::new() };
        let mut end = i;
        if let Some((_, sep, rest)) = &m {
            if *sep == ':' {
                hk.commands.push(Command { app: String::new(), command: without_comment(rest) });
            } else if !previous_plain {
                let mut e = i;
                let mut entry = without_comment(rest);
                while e < lines.len() && !entry.starts_with(']') {
                    if let Some((app, cmd)) = match_app(&entry) {
                        hk.commands.push(Command { app: if app == "Default" { String::new() } else { app }, command: cmd });
                    } else if !entry.is_empty() {
                        break;
                    }
                    e += 1;
                    entry = without_comment(lines.get(e).map(String::as_str).unwrap_or(""));
                }
                if e < lines.len() && entry.starts_with(']') {
                    end = e;
                } else {
                    hk.commands.clear();
                }
            }
        }
        if hk.commands.is_empty() || (!block && hk.commands[0].command.is_empty()) {
            if file.problem.is_none() {
                file.problem = Some(Problem::Line { line: i + 1 });
            }
            break;
        }
        hk.keys = split_keys(&m.as_ref().unwrap().0);
        if let Some(unknown) = hk.keys.iter().find(|k| !is_key(k)) {
            if file.problem.is_none() {
                file.problem = Some(Problem::Key { line: i + 1, key: unknown.clone() });
            }
        }
        if let Some(t) = title.take() {
            file.sections.push(t);
        }
        hk.section = file.sections.len() - 1;
        file.hotkeys.push(hk);
        i = end + 1;
    }
    if !matches!(file.shell.as_str(), "pwsh" | "powershell" | "cmd") {
        file.problem = Some(Problem::Shell);
    } else if !file.hotkeys.iter().any(|h| !h.block) && file.problem.is_none() {
        file.problem = Some(Problem::None);
    }
    file
}

pub fn problem_text(p: &Problem) -> String {
    match p {
        Problem::Shell => "whkd won't start without a .shell line.".into(),
        Problem::None => "whkd won't start without a hotkey for every app.".into(),
        Problem::Key { line, key } => format!("whkd has no key named \"{key}\", on line {line}."),
        Problem::Line { line } => format!("whkd ignores everything from line {line} on."),
    }
}

/// A row of the hotkey list: a section title, or keycaps with what they do.
pub enum Row {
    Title(String),
    Hotkey { keys: Vec<String>, what: String },
}

pub fn rows(file: &File, filter: &str) -> Vec<Row> {
    let words: Vec<String> = filter.to_lowercase().split_whitespace().map(str::to_string).collect();
    let mut out = Vec::new();
    let mut section: Option<usize> = None;
    for h in &file.hotkeys {
        let comment = comment_of(&file.lines[h.start]);
        let comment = comment.trim_start().trim_start_matches('#').trim().to_string();
        let what = if !comment.is_empty() {
            comment
        } else {
            h.commands
                .iter()
                .map(|c| if c.app.is_empty() { c.command.clone() } else { format!("{}: {}", c.app, c.command) })
                .collect::<Vec<_>>()
                .join(" · ")
        };
        let title = file.sections.get(h.section).cloned().unwrap_or_default();
        let labels: Vec<String> = h.keys.iter().map(|k| key_label(k)).collect();
        let hay = [title.clone(), what.clone()].into_iter().chain(h.keys.iter().cloned()).chain(labels.iter().cloned()).collect::<Vec<_>>().join(" ").to_lowercase();
        if !words.iter().all(|w| hay.contains(w)) {
            continue;
        }
        if section != Some(h.section) && !title.is_empty() {
            out.push(Row::Title(title));
        }
        section = Some(h.section);
        out.push(Row::Hotkey { keys: labels, what });
    }
    out
}

pub fn path() -> std::path::PathBuf {
    match std::env::var("WHKD_CONFIG_HOME") {
        Ok(d) if !d.is_empty() => std::path::PathBuf::from(d).join("whkdrc"),
        _ => std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(r".config\whkdrc"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_the_real_file() {
        let text = std::fs::read_to_string(path()).unwrap_or_default();
        if text.is_empty() {
            return;
        }
        let f = parse(&text);
        assert!(f.problem.is_none(), "{:?}", f.problem.map(|p| problem_text(&p)));
        assert!(!f.hotkeys.is_empty());
        assert!(!rows(&f, "").is_empty());
    }
    #[test]
    fn labels() {
        assert_eq!(key_label("alt"), "Alt");
        assert_eq!(key_label("oem_comma"), ",");
        assert_eq!(key_label("f5"), "F5");
        assert_eq!(key_label("media_next_track"), "Media next track");
    }
}
