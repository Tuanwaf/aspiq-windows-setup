// Hotkey strings as YASB writes them ("alt+shift+u") to RegisterHotKey's modifiers and virtual key.

use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub fn parse(s: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut mods = HOT_KEY_MODIFIERS(0);
    let mut key = None;
    for part in s.to_lowercase().split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part {
            "win" | "windows" | "super" | "meta" => mods |= MOD_WIN,
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            k => {
                if key.is_some() {
                    return None;
                }
                key = Some(vk(k)?);
            }
        }
    }
    Some((mods | MOD_NOREPEAT, key?))
}

fn vk(k: &str) -> Option<u32> {
    let b = k.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit()) {
        return Some(b[0].to_ascii_uppercase() as u32);
    }
    if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=24).contains(n)) {
        return Some(0x70 + n - 1);
    }
    if let Some(n) = k.strip_prefix("numpad").and_then(|n| n.parse::<u32>().ok()).filter(|n| *n <= 9) {
        return Some(0x60 + n);
    }
    Some(match k {
        "space" => 0x20,
        "tab" => 0x09,
        "enter" | "return" => 0x0D,
        "esc" | "escape" => 0x1B,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" | "ins" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "pause" => 0x13,
        "capslock" | "caps" => 0x14,
        "numlock" => 0x90,
        "scrolllock" => 0x91,
        "printscreen" | "prtsc" => 0x2C,
        "multiply" => 0x6A,
        "add" => 0x6B,
        "subtract" => 0x6D,
        "decimal" => 0x6E,
        "divide" => 0x6F,
        "semicolon" => 0xBA,
        "equal" | "equals" => 0xBB,
        "comma" => 0xBC,
        "minus" => 0xBD,
        "period" => 0xBE,
        "slash" => 0xBF,
        "backquote" | "grave" => 0xC0,
        "bracketleft" => 0xDB,
        "backslash" => 0xDC,
        "bracketright" => 0xDD,
        "quote" => 0xDE,
        _ => return None,
    })
}

/// Registers the scene's hotkeys on a window (failures are only logged, as YASB does).
pub fn register(hwnd: windows::Win32::Foundation::HWND, keys: &[(u32, String)]) {
    for (id, k) in keys {
        match parse(k) {
            Some((mods, vk)) => unsafe {
                if RegisterHotKey(hwnd, *id as i32, mods, vk).is_err() {
                    eprintln!("hotkey {k} may be in use by another application");
                }
            },
            None => eprintln!("hotkey {k}: not understood"),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn keys() {
        let (m, k) = super::parse("alt+shift+u").unwrap();
        assert_eq!(k, b'U' as u32);
        assert!(m.0 & super::MOD_ALT.0 != 0 && m.0 & super::MOD_SHIFT.0 != 0);
        assert_eq!(super::parse("alt+space").unwrap().1, 0x20);
        assert!(super::parse("alt+a+b").is_none());
    }
}
