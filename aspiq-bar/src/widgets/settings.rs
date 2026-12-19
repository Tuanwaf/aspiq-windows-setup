// The theme's settings (ThemeSettings in YASB): %LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\
// settings.json. Kept in the same place so YASB and this bar share them while both exist.

use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"YASB\data\ashbornxs.yasbelestia")
}

pub fn read() -> serde_json::Value {
    std::fs::read_to_string(data_dir().join(r"FrameWelcome\settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::Value::Null)
}

pub fn string(key: &str) -> Option<String> {
    read().get(key).and_then(|v| v.as_str()).map(str::to_string)
}

pub fn bool(key: &str) -> Option<bool> {
    read().get(key).and_then(|v| v.as_bool())
}

/// Sets one key, rewriting the whole file (pretty, 2-space indent, as YASB writes it).
pub fn set(key: &str, value: serde_json::Value) {
    let mut v = read();
    if !v.is_object() {
        v = serde_json::json!({});
    }
    v[key] = value;
    let path = data_dir().join(r"FrameWelcome\settings.json");
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, serde_json::to_string_pretty(&v).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}
