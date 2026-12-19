// Web data for the dashboard: weather (Open-Meteo), holidays (Nager.Date), Claude usage, lyrics (LRCLIB).
// Everything runs on worker threads; the public functions only read shared state and start work, never block.
// Finished work calls crate::host::notify(), which wakes the UI.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::*;

// ---------------------------------------------------------------- shared helpers

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn local_appdata() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
}

fn read_json(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Writes through a temp file in the same folder and renames it over the target (MoveFileEx REPLACE_EXISTING).
fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = path.with_file_name(format!("{name}.{}.{}.tmp", std::process::id(), now_ms()));
    std::fs::write(&temp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&temp, path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        e.to_string()
    })
}

/// JavaScript's encodeURIComponent.
pub fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// "yyyy-mm-dd…" → (y, m, d)
fn parse_date(s: &str) -> Option<(i64, i64, i64)> {
    let y = s.get(0..4)?.parse().ok()?;
    let m = s.get(5..7)?.parse().ok()?;
    let d = s.get(8..10)?.parse().ok()?;
    (s.as_bytes().get(4) == Some(&b'-') && s.as_bytes().get(7) == Some(&b'-')).then_some((y, m, d))
}

/// 0 = Monday … 6 = Sunday
fn weekday(y: i64, m: i64, d: i64) -> u32 {
    // 1970-01-01 was a Thursday (3)
    (days_from_civil(y, m, d) + 3).rem_euclid(7) as u32
}

/// An ISO 8601 date-time ("2026-12-19T13:00:00.123+00:00", "…Z", no offset = UTC) as unix ms.
fn parse_iso_ms(s: &str) -> Option<u64> {
    let (y, mo, d) = parse_date(s)?;
    let t = s.get(11..)?;
    let num = |a: usize, b: usize| -> Option<i64> { t.get(a..b)?.parse().ok() };
    let (h, mi) = (num(0, 2)?, num(3, 5)?);
    let mut rest = &t[5..];
    let mut sec = 0.0f64;
    if let Some(r) = rest.strip_prefix(':') {
        let end = r.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(r.len());
        sec = r[..end].parse().ok()?;
        rest = &r[end..];
    }
    let offset_min = match rest.chars().next() {
        None | Some('Z') | Some('z') => 0,
        Some(sign @ ('+' | '-')) => {
            let o = &rest[1..];
            let oh: i64 = o.get(0..2)?.parse().ok()?;
            let om: i64 = o.get(2..).map(|x| x.trim_start_matches(':')).filter(|x| !x.is_empty()).map_or(Some(0), |x| x.get(0..2)?.parse().ok())?;
            let v = oh * 60 + om;
            if sign == '-' { -v } else { v }
        }
        _ => return None,
    };
    let secs = days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 - offset_min * 60;
    let ms = secs as f64 * 1000.0 + sec * 1000.0;
    (ms >= 0.0).then_some(ms.round() as u64)
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

// ---------------------------------------------------------------- HTTP

struct Handle(*mut core::ffi::c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

const TIMEOUT_MS: i32 = 15_000;

/// HTTPS GET with WinHTTP (system proxy, 15 s timeouts, no redirects, User-Agent "aspiq-bar"). Blocking: call it
/// from worker threads only. Returns (status, body). The error never contains the headers.
pub fn get(url: &str, headers: &[(&str, &str)]) -> Result<(u16, String), String> {
    let rest = url.strip_prefix("https://").ok_or("only https URLs are supported")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| "bad port")?),
        None => (authority, 443u16),
    };
    let os = |what: &str| format!("{what} failed: {}", windows::core::Error::from_win32().message());
    unsafe {
        let session = Handle(WinHttpOpen(w!("aspiq-bar"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if session.0.is_null() {
            return Err(os("WinHttpOpen"));
        }
        let _ = WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS);
        let connect = Handle(WinHttpConnect(session.0, &HSTRING::from(host), port, 0));
        if connect.0.is_null() {
            return Err(os("WinHttpConnect"));
        }
        let request = Handle(WinHttpOpenRequest(
            connect.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err(os("WinHttpOpenRequest"));
        }
        let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
        let _ = WinHttpSetOption(Some(request.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never));

        let mut extra = String::new();
        for (k, v) in headers {
            extra.push_str(k);
            extra.push_str(": ");
            extra.push_str(v);
            extra.push_str("\r\n");
        }
        let wide: Vec<u16> = extra.encode_utf16().collect();
        // The header text holds secrets (the Claude token): zeroed below, never formatted into an error.
        let sent = WinHttpSendRequest(request.0, (!wide.is_empty()).then_some(&wide[..]), None, 0, 0, 0);
        let mut wide = wide;
        wide.iter_mut().for_each(|c| *c = 0);
        drop(extra);
        sent.map_err(|e| format!("request failed: {}", e.message()))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| format!("no response: {}", e.message()))?;

        let mut status: u32 = 0;
        let mut len = 4u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut _),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(|e| format!("no status: {}", e.message()))?;

        let mut body = Vec::new();
        let mut buf = vec![0u8; 16384];
        loop {
            let mut read = 0u32;
            WinHttpReadData(request.0, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut read)
                .map_err(|e| format!("read failed: {}", e.message()))?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buf[..read as usize]);
            if body.len() > 32 << 20 {
                return Err("response too large".into());
            }
        }
        Ok((status as u16, String::from_utf8_lossy(&body).into_owned()))
    }
}

fn get_json(url: &str, headers: &[(&str, &str)]) -> Result<(u16, Option<Value>), String> {
    let (status, body) = get(url, headers)?;
    Ok((status, serde_json::from_str(&body).ok()))
}

// ---------------------------------------------------------------- weather

pub mod weather {
    use super::*;
    use std::sync::LazyLock;

    #[derive(Clone, Default, Debug)]
    pub struct Day {
        /// 0 = Monday … 6 = Sunday
        pub weekday: u32,
        /// YASB condition key, e.g. "rainyDay"
        pub condition: String,
        /// e.g. "31°C"
        pub high: String,
        pub low: String,
    }

    #[derive(Clone, Default, Debug)]
    pub struct Forecast {
        pub ready: bool,
        pub condition: String,
        /// "25°C"
        pub temp: String,
        pub condition_text: String,
        pub feels: String,
        pub max_temp: String,
        pub min_temp: String,
        /// "78%"
        pub humidity: String,
        /// "12 km/h"
        pub wind: String,
        /// "40%"
        pub rain_chance: String,
        /// place name, e.g. "Cyberjaya"
        pub location: String,
        pub days: Vec<Day>,
    }

    #[derive(Clone, Debug)]
    pub struct Place {
        pub name: String,
        /// "Selangor, Malaysia"
        pub region: String,
    }

    const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast";
    const SEARCH_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
    const ID: &str = "weather";
    const MAX_AGE_MS: u64 = 15 * 60 * 1000;
    const RETRY_MS: u64 = 5 * 60 * 1000;
    const SEARCH_DELAY_MS: u64 = 400;
    // The same fields YASB asks for, so its covers() check accepts the cache this writes
    const CURRENT: &str = "temperature_2m,apparent_temperature,relative_humidity_2m,is_day,precipitation,rain,showers,snowfall,weather_code,cloud_cover,pressure_msl,wind_speed_10m,wind_direction_10m,wind_gusts_10m";
    const HOURLY: &str = "temperature_2m,apparent_temperature,relative_humidity_2m,dew_point_2m,precipitation_probability,precipitation,rain,showers,snowfall,weather_code,cloud_cover,pressure_msl,visibility,wind_speed_10m,wind_direction_10m,wind_gusts_10m,uv_index,is_day";
    const DAILY: &str = "weather_code,temperature_2m_max,temperature_2m_min,apparent_temperature_max,apparent_temperature_min,sunrise,sunset,daylight_duration,uv_index_max,precipitation_sum,rain_sum,showers_sum,snowfall_sum,precipitation_hours,precipitation_probability_max,wind_speed_10m_max,wind_gusts_10m_max,wind_direction_10m_dominant";
    const PLACE_FIELDS: [&str; 8] = ["name", "latitude", "longitude", "country", "admin1", "admin2", "admin3", "timezone"];

    #[derive(Default)]
    struct State {
        busy: bool,
        /// unix ms when the next check (file re-read, fetch if stale) is due
        next_due: u64,
        /// bumped by set_location; work for an older place is dropped
        place_gen: u64,
        forecast: Forecast,
        query: String,
        search_gen: u64,
        results: Vec<(Place, Value)>,
    }

    static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
    /// Serialises this process's read-modify-write of locations.json.
    static FILE: Mutex<()> = Mutex::new(());
    /// Tests point this at a copy so the user's place is never changed.
    static PATH_OVERRIDE: Mutex<Option<PathBuf>> = Mutex::new(None);

    fn path() -> PathBuf {
        lock(&PATH_OVERRIDE)
            .clone()
            .unwrap_or_else(|| local_appdata().join(r"YASB\services\weather\locations.json"))
    }

    /// The forecast (cached; refreshes in the background when older than 15 min).
    pub fn get() -> Forecast {
        let mut s = lock(&STATE);
        if !s.busy && now_ms() >= s.next_due {
            s.busy = true;
            let gen = s.place_gen;
            std::thread::spawn(move || refresh(gen, false));
        }
        s.forecast.clone()
    }

    /// Searches places (debounced 400 ms, needs 2+ letters).
    pub fn search(text: &str) {
        let text = text.trim().to_string();
        let mut s = lock(&STATE);
        if text == s.query {
            return;
        }
        s.query = text.clone();
        s.search_gen += 1;
        let gen = s.search_gen;
        let (name, region) = match text.split_once(',') {
            Some((n, r)) => (n.trim().to_string(), r.trim().to_string()),
            None => (text.clone(), String::new()),
        };
        if name.chars().count() < 2 {
            let had = !s.results.is_empty();
            s.results.clear();
            drop(s);
            if had {
                crate::host::notify();
            }
            return;
        }
        drop(s);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(SEARCH_DELAY_MS));
            if lock(&STATE).search_gen != gen {
                return;
            }
            let url = format!("{SEARCH_URL}?name={}&count=10&language=en&format=json", urlencode(&name));
            let found = match get_json(&url, &[]) {
                Ok((200, Some(v))) => v.get("results").and_then(Value::as_array).cloned().unwrap_or_default(),
                _ => Vec::new(),
            };
            let want = fold(&region);
            let results: Vec<(Place, Value)> = found
                .into_iter()
                .filter(|r| r.get("latitude").and_then(Value::as_f64).is_some() && r.get("longitude").and_then(Value::as_f64).is_some())
                .filter(|r| {
                    want.is_empty()
                        || ["admin3", "admin2", "admin1", "country", "country_code"]
                            .iter()
                            .any(|k| !str_of(r, k).is_empty() && fold(str_of(r, k)).starts_with(&want))
                })
                .map(|r| {
                    let region = [str_of(&r, "admin1"), str_of(&r, "country")]
                        .iter()
                        .filter(|p| !p.is_empty())
                        .copied()
                        .collect::<Vec<_>>()
                        .join(", ");
                    (Place { name: str_of(&r, "name").to_string(), region }, r)
                })
                .collect();
            let mut s = lock(&STATE);
            if s.search_gen == gen {
                s.results = results;
                drop(s);
                crate::host::notify();
            }
        });
    }

    pub fn results() -> Vec<Place> {
        lock(&STATE).results.iter().map(|(p, _)| p.clone()).collect()
    }

    /// Chooses results()[i]: saves it to YASB's locations.json and refetches.
    pub fn set_location(i: usize) {
        let mut s = lock(&STATE);
        let Some((place, raw)) = s.results.get(i).cloned() else { return };
        s.place_gen += 1;
        let gen = s.place_gen;
        s.busy = true;
        s.forecast = Forecast { location: place.name.clone(), ..Default::default() };
        drop(s);
        crate::host::notify();
        std::thread::spawn(move || {
            let same;
            {
                let _f = lock(&FILE);
                let p = path();
                let mut root = match read_json(&p) {
                    Some(v @ Value::Object(_)) => v,
                    _ => Value::Object(Default::default()),
                };
                let old = root.get(ID).cloned().unwrap_or(Value::Null);
                let coords = |v: &Value| (v.get("latitude").and_then(Value::as_f64), v.get("longitude").and_then(Value::as_f64));
                same = coords(&old) == coords(&raw) && coords(&old).0.is_some() && str_of(&old, "name") == str_of(&raw, "name");
                let mut entry = if same { old.as_object().cloned().unwrap_or_default() } else { Default::default() };
                for k in PLACE_FIELDS {
                    let v = match raw.get(k) {
                        Some(v) if !v.is_null() => v.clone(),
                        _ if k == "latitude" || k == "longitude" => Value::from(0.0),
                        _ => Value::from(""),
                    };
                    entry.insert(k.to_string(), v);
                }
                if !same {
                    entry.insert("units".into(), Value::from("metric"));
                }
                root[ID] = Value::Object(entry);
                let _ = save(&p, &root);
            }
            refresh(gen, !same);
        });
    }

    fn save(p: &Path, root: &Value) -> Result<(), String> {
        // YASB writes indent 2, non-ASCII kept; CRLF as Python's text mode does on Windows
        let text = serde_json::to_string_pretty(root).map_err(|e| e.to_string())?.replace('\n', "\r\n");
        write_atomic(p, &text)
    }

    /// Re-reads locations.json, shows its cache, and fetches when it is stale (or `force`).
    fn refresh(gen: u64, force: bool) {
        let finish = |next: u64, forecast: Option<Forecast>| {
            let mut s = lock(&STATE);
            if s.place_gen == gen {
                s.busy = false;
                s.next_due = next;
                if let Some(f) = forecast {
                    s.forecast = f;
                }
            }
            drop(s);
            crate::host::notify();
        };
        let p = path();
        let entry = read_json(&p).and_then(|v| v.get(ID).cloned());
        let Some(entry) = entry else {
            return finish(now_ms() + MAX_AGE_MS, Some(Forecast::default()));
        };
        let cached = entry.get("cached_data").filter(|c| c.get("current").is_some());
        let metric = entry.get("units").and_then(Value::as_str).map_or(true, |u| u == "metric");
        let updated = entry.get("last_updated_ms").and_then(Value::as_u64).unwrap_or(0);
        if let Some(c) = cached.filter(|_| metric) {
            let f = build(&entry, c);
            let mut s = lock(&STATE);
            if s.place_gen == gen {
                s.forecast = f;
            }
            drop(s);
            crate::host::notify();
        }
        let now = now_ms();
        let fresh = cached.is_some() && metric && now.saturating_sub(updated) < MAX_AGE_MS && updated <= now;
        if fresh && !force {
            return finish(updated + MAX_AGE_MS, None);
        }
        let (Some(lat), Some(lon)) = (entry.get("latitude").and_then(Value::as_f64), entry.get("longitude").and_then(Value::as_f64)) else {
            return finish(now + MAX_AGE_MS, None);
        };
        let url = format!(
            "{FORECAST_URL}?latitude={lat}&longitude={lon}&current={CURRENT}&hourly={HOURLY}&daily={DAILY}\
             &forecast_days=5&timezone=auto&temperature_unit=celsius&wind_speed_unit=kmh&precipitation_unit=mm"
        );
        let data = match get_json(&url, &[]) {
            Ok((200, Some(v))) if v.get("current").is_some() && v.get("daily").is_some() => v,
            _ => return finish(now_ms() + RETRY_MS, None),
        };
        let stamp = now_ms();
        {
            let _f = lock(&FILE);
            if let Some(mut root) = read_json(&p).filter(Value::is_object) {
                // only if the place is still the one fetched for
                let still = root.get(ID).map_or(false, |e| {
                    e.get("latitude").and_then(Value::as_f64) == Some(lat) && e.get("longitude").and_then(Value::as_f64) == Some(lon)
                });
                if still && lock(&STATE).place_gen == gen {
                    let e = &mut root[ID];
                    e["cached_data"] = data.clone();
                    e["last_updated_ms"] = Value::from(stamp);
                    e["units"] = Value::from("metric");
                    let _ = save(&p, &root);
                }
            }
        }
        finish(stamp + MAX_AGE_MS, Some(build(&entry, &data)))
    }

    /// Rounded half up, as QML's Math.round() and YASB's whole() round.
    fn whole(v: f64) -> i64 {
        (v + 0.5).floor() as i64
    }

    fn temp(v: Option<f64>) -> String {
        v.map(|t| format!("{}°C", whole(t))).unwrap_or_default()
    }

    /// YASB's conditions.py: a WMO code as (kind, text).
    pub fn condition(code: i64) -> (&'static str, &'static str) {
        match code {
            0 => ("sunny", "Clear sky"),
            1 => ("cloudy", "Mainly clear"),
            2 => ("cloudy", "Partly cloudy"),
            3 => ("cloudy", "Overcast"),
            45 => ("foggy", "Fog"),
            48 => ("foggy", "Depositing rime fog"),
            51 => ("drizzle", "Light drizzle"),
            53 => ("drizzle", "Moderate drizzle"),
            55 => ("drizzle", "Dense drizzle"),
            56 => ("drizzle", "Light freezing drizzle"),
            57 => ("drizzle", "Dense freezing drizzle"),
            61 => ("rainy", "Slight rain"),
            63 => ("rainy", "Moderate rain"),
            65 => ("rainy", "Heavy rain"),
            66 => ("rainy", "Light freezing rain"),
            67 => ("rainy", "Heavy freezing rain"),
            71 => ("snowy", "Slight snow fall"),
            73 => ("snowy", "Moderate snow fall"),
            75 => ("snowy", "Heavy snow fall"),
            77 => ("snowy", "Snow grains"),
            80 => ("rainy", "Slight rain showers"),
            81 => ("rainy", "Moderate rain showers"),
            82 => ("rainy", "Violent rain showers"),
            85 => ("snowy", "Slight snow showers"),
            86 => ("snowy", "Heavy snow showers"),
            95 => ("thunderstorm", "Thunderstorm"),
            96 => ("thunderstorm", "Thunderstorm with slight hail"),
            99 => ("thunderstorm", "Thunderstorm with heavy hail"),
            _ => ("default", "Unknown"),
        }
    }

    /// The picture key: `<kind>Day` / `<kind>Night`, sunny at night = clearNight, unknown = default.
    pub fn condition_key(kind: &str, day: bool) -> String {
        match (kind, day) {
            ("default", _) => "default".into(),
            ("sunny", false) => "clearNight".into(),
            (k, true) => format!("{k}Day"),
            (k, false) => format!("{k}Night"),
        }
    }

    fn build(entry: &Value, data: &Value) -> Forecast {
        let cur = &data["current"];
        let daily = &data["daily"];
        let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64);
        let at = |k: &str, i: usize| daily.get(k).and_then(|a| a.get(i)).and_then(Value::as_f64);
        let dates: Vec<&str> = daily.get("time").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        // today in the place's own time zone: the current reading's date
        let today = cur.get("time").and_then(Value::as_str).and_then(|t| t.get(0..10)).unwrap_or("");
        let first = dates.iter().position(|d| *d == today).unwrap_or(0);
        let code = num(cur, "weather_code").map_or(-1, |c| c as i64);
        let is_day = num(cur, "is_day").map_or(true, |d| d != 0.0);
        let (kind, text) = condition(code);
        let days = (first..dates.len())
            .take(5)
            .filter_map(|i| {
                let (y, m, d) = parse_date(dates[i])?;
                let code = at("weather_code", i).map_or(-1, |c| c as i64);
                Some(Day {
                    weekday: weekday(y, m, d),
                    condition: condition_key(condition(code).0, true),
                    high: temp(at("temperature_2m_max", i)),
                    low: temp(at("temperature_2m_min", i)),
                })
            })
            .collect();
        Forecast {
            ready: cur.is_object(),
            condition: condition_key(kind, is_day),
            temp: temp(num(cur, "temperature_2m")),
            condition_text: text.to_string(),
            feels: temp(num(cur, "apparent_temperature")),
            max_temp: temp(at("temperature_2m_max", first)),
            min_temp: temp(at("temperature_2m_min", first)),
            humidity: num(cur, "relative_humidity_2m").map(|h| format!("{}%", whole(h))).unwrap_or_default(),
            wind: num(cur, "wind_speed_10m").map(|w| format!("{} km/h", whole(w))).unwrap_or_default(),
            rain_chance: at("precipitation_probability_max", first).map(|p| format!("{}%", whole(p))).unwrap_or_default(),
            location: str_of(entry, "name").to_string(),
            days,
        }
    }

    /// Lowercase without accents, so "Zurich" matches "Zürich" (NFD, combining marks dropped).
    pub fn fold(s: &str) -> String {
        use windows::Win32::Globalization::{NormalizeString, NormalizationD};
        let src: Vec<u16> = s.encode_utf16().collect();
        if src.is_empty() {
            return String::new();
        }
        let decomposed = unsafe {
            let n = NormalizeString(NormalizationD, &src, None);
            let mut out = vec![0u16; n.max(0) as usize + 8];
            let n = NormalizeString(NormalizationD, &src, Some(&mut out));
            if n > 0 {
                out.truncate(n as usize);
                String::from_utf16_lossy(&out)
            } else {
                s.to_string()
            }
        };
        decomposed
            .chars()
            .filter(|c| !matches!(*c as u32, 0x300..=0x36f | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff | 0x20d0..=0x20ff | 0xfe20..=0xfe2f))
            .flat_map(char::to_lowercase)
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn busy() -> bool {
        lock(&STATE).busy
    }

    #[cfg(test)]
    pub(crate) fn use_file_for_test(p: PathBuf) {
        *lock(&PATH_OVERRIDE) = Some(p);
        let mut s = lock(&STATE);
        s.place_gen += 1;
        s.busy = false;
        s.next_due = 0;
        s.forecast = Forecast::default();
    }
}

// ---------------------------------------------------------------- holidays

pub mod holidays {
    use super::*;
    use std::collections::{HashMap, HashSet};
    use std::sync::LazyLock;

    const RETRY_MS: u64 = 10 * 60 * 1000;

    #[derive(Default)]
    struct State {
        years: HashMap<i32, Vec<(String, String)>>,
        busy: HashSet<i32>,
        /// unix ms of the last failed fetch (not cached)
        failed: HashMap<i32, u64>,
    }

    static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
    static COUNTRY: LazyLock<String> = LazyLock::new(locale_country);
    static FILE: Mutex<()> = Mutex::new(());

    fn path() -> PathBuf {
        local_appdata().join(r"YASB\data\ashbornxs.yasbelestia\FrameWelcome\holidays.json")
    }

    fn locale_country() -> String {
        let mut buf = [0u16; 85];
        let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buf) };
        if n <= 1 {
            return String::new();
        }
        let name = String::from_utf16_lossy(&buf[..n as usize - 1]);
        let region = name.rsplit(['-', '_']).next().unwrap_or("");
        if name.contains(['-', '_']) && region.len() == 2 && region.chars().all(|c| c.is_ascii_alphabetic()) {
            region.to_ascii_uppercase()
        } else {
            String::new()
        }
    }

    /// The country code holidays are for (e.g. "MY"), from the user's locale.
    pub fn country() -> String {
        COUNTRY.clone()
    }

    /// (yyyy-mm-dd, name) of a year's public holidays; None while loading (starts the fetch).
    pub fn year(year: i32) -> Option<Vec<(String, String)>> {
        let cc = country();
        if cc.is_empty() {
            return Some(Vec::new());
        }
        let mut s = lock(&STATE);
        if let Some(v) = s.years.get(&year) {
            return Some(v.clone());
        }
        if s.busy.contains(&year) {
            return None;
        }
        if let Some(&t) = s.failed.get(&year) {
            if now_ms().saturating_sub(t) < RETRY_MS {
                return Some(Vec::new());
            }
        }
        s.busy.insert(year);
        drop(s);
        std::thread::spawn(move || load(cc, year));
        None
    }

    fn parse_cached(v: &Value) -> Option<Vec<(String, String)>> {
        Some(
            v.as_array()?
                .iter()
                .filter_map(|h| Some((h.get("date")?.as_str()?.to_string(), h.get("name")?.as_str()?.to_string())))
                .collect(),
        )
    }

    /// Fetches from Nager.Date: Ok(Some(list)) to cache, Ok(None) = not cached (network or server error).
    pub(crate) fn fetch(cc: &str, year: i32) -> Option<Vec<(String, String)>> {
        let url = format!("https://date.nager.at/api/v3/PublicHolidays/{year}/{cc}");
        let (status, body) = get(&url, &[]).unwrap_or((0, String::new()));
        match status {
            200 => {
                let v: Value = serde_json::from_str(&body).ok()?;
                Some(
                    v.as_array()?
                        .iter()
                        .filter(|h| h.get("global").and_then(Value::as_bool) == Some(true))
                        .filter_map(|h| {
                            let date = h.get("date")?.as_str()?.to_string();
                            let name = [str_of(h, "localName"), str_of(h, "name")].into_iter().find(|n| !n.is_empty())?.to_string();
                            Some((date, name))
                        })
                        .collect(),
                )
            }
            0 | 500.. => None,
            204 | 404 => Some(Vec::new()),
            // other 4xx: the request itself is wrong (unknown country, …) and won't get better
            _ => Some(Vec::new()),
        }
    }

    fn load(cc: String, year: i32) {
        let key = format!("{cc}-{year}");
        let cached = read_json(&path()).and_then(|v| v.get(&key).and_then(parse_cached));
        let result = cached.or_else(|| {
            let list = fetch(&cc, year)?;
            let _f = lock(&FILE);
            let mut root = read_json(&path()).filter(Value::is_object).unwrap_or_else(|| Value::Object(Default::default()));
            root[&key] = Value::Array(
                list.iter().map(|(d, n)| serde_json::json!({ "date": d, "name": n })).collect(),
            );
            if let Ok(text) = serde_json::to_string(&root) {
                let _ = write_atomic(&path(), &text);
            }
            Some(list)
        });
        let mut s = lock(&STATE);
        s.busy.remove(&year);
        match result {
            Some(list) => {
                s.failed.remove(&year);
                s.years.insert(year, list);
            }
            None => {
                s.failed.insert(year, now_ms());
            }
        }
        drop(s);
        crate::host::notify();
    }
}

// ---------------------------------------------------------------- github

/// A GitHub user's contribution calendar (the green squares), from the public page
/// https://github.com/users/<user>/contributions: no token, so only public activity (plus private activity counted
/// anonymously when the profile shows it). Cached in %LOCALAPPDATA%\AspiqBar\github-contributions.json, refreshed
/// hourly. ASPIQ_GITHUB_USER overrides the user.
pub mod github {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, LazyLock};

    const USER: &str = "Tuanwaf";
    const REFRESH_MS: u64 = 60 * 60 * 1000;
    const RETRY_MS: u64 = 10 * 60 * 1000;

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Day {
        /// GitHub's shade, 0 (none) to 4 (most), relative to the user's own year
        pub level: u8,
        pub count: u32,
    }

    #[derive(Clone, Default)]
    pub struct Calendar {
        pub user: String,
        /// yyyy-mm-dd -> day; empty until loaded
        pub days: Arc<HashMap<String, Day>>,
        pub loading: bool,
        /// the last fetch failed (days may still hold the cached copy)
        pub failed: bool,
    }

    #[derive(Default)]
    struct State {
        cal: Calendar,
        fetched: u64,
        failed_at: u64,
        busy: bool,
        started: bool,
    }

    static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

    pub fn user() -> String {
        std::env::var("ASPIQ_GITHUB_USER").ok().filter(|u| !u.trim().is_empty()).unwrap_or_else(|| USER.to_string())
    }

    fn path() -> PathBuf {
        local_appdata().join(r"AspiqBar\github-contributions.json")
    }

    /// The calendar as it is now; starts a load or a refresh when due. Never blocks.
    pub fn get() -> Calendar {
        let mut s = lock(&STATE);
        let now = now_ms();
        let due = !s.started
            || (now.saturating_sub(s.fetched) >= REFRESH_MS && now.saturating_sub(s.failed_at) >= RETRY_MS);
        if due && !s.busy {
            let first = !s.started;
            s.started = true;
            s.busy = true;
            s.cal.loading = true;
            std::thread::spawn(move || load(first));
        }
        s.cal.clone()
    }

    fn load(first: bool) {
        let user = user();
        if first {
            // the cached copy first, so the squares show at once
            if let Some(v) = read_json(&path()).filter(|v| str_of(v, "user").eq_ignore_ascii_case(&user)) {
                let days = from_cache(&v);
                let fetched = v.get("fetched").and_then(Value::as_u64).unwrap_or(0);
                let mut s = lock(&STATE);
                s.cal.user = user.clone();
                s.cal.days = Arc::new(days);
                s.fetched = fetched;
                if now_ms().saturating_sub(fetched) < REFRESH_MS {
                    s.busy = false;
                    s.cal.loading = false;
                    drop(s);
                    crate::host::notify();
                    return;
                }
                drop(s);
                crate::host::notify();
            }
        }
        let url = format!("https://github.com/users/{}/contributions", urlencode(&user));
        let days = match super::get(&url, &[]) {
            Ok((200, body)) => Some(parse(&body)).filter(|d| !d.is_empty()),
            _ => None,
        };
        let mut s = lock(&STATE);
        s.busy = false;
        s.cal.loading = false;
        s.cal.user = user.clone();
        match days {
            Some(days) => {
                let now = now_ms();
                let list: Vec<Value> = {
                    let mut keys: Vec<&String> = days.keys().collect();
                    keys.sort();
                    keys.into_iter().map(|k| serde_json::json!([k, days[k].level, days[k].count])).collect()
                };
                let text = serde_json::json!({ "user": user, "fetched": now, "days": list }).to_string();
                let _ = write_atomic(&path(), &text);
                s.cal.days = Arc::new(days);
                s.cal.failed = false;
                s.fetched = now;
            }
            None => {
                s.cal.failed = true;
                s.failed_at = now_ms();
            }
        }
        drop(s);
        crate::host::notify();
    }

    fn from_cache(v: &Value) -> HashMap<String, Day> {
        v.get("days")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|d| {
                        let d = d.as_array()?;
                        let date = d.first()?.as_str()?.to_string();
                        let level = d.get(1)?.as_u64()? as u8;
                        let count = d.get(2)?.as_u64()? as u32;
                        Some((date, Day { level, count }))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
        let pat = format!(" {name}=\"");
        let i = tag.find(&pat)? + pat.len();
        let n = tag[i..].find('"')?;
        Some(&tag[i..i + n])
    }

    /// The day cells (<td data-date data-level id>) and their tooltips (<tool-tip for=id>"5 contributions on …").
    pub(crate) fn parse(html: &str) -> HashMap<String, Day> {
        let mut counts: HashMap<&str, u32> = HashMap::new();
        let mut rest = html;
        while let Some(i) = rest.find("<tool-tip ") {
            rest = &rest[i..];
            let Some(close) = rest.find('>') else { break };
            let tag = &rest[..close];
            let body = &rest[close + 1..];
            let text = &body[..body.find("</tool-tip>").unwrap_or(0)];
            if let Some(id) = attr(tag, "for") {
                let digits: String = text.trim().chars().take_while(|c| c.is_ascii_digit() || *c == ',').filter(|c| *c != ',').collect();
                counts.insert(id, digits.parse().unwrap_or(0));
            }
            rest = body;
        }
        let mut days = HashMap::new();
        let mut rest = html;
        while let Some(i) = rest.find("<td ") {
            rest = &rest[i..];
            let Some(close) = rest.find('>') else { break };
            let tag = &rest[..close];
            if let (Some(date), Some(level)) = (attr(tag, "data-date"), attr(tag, "data-level")) {
                let level = level.parse::<u8>().unwrap_or(0).min(4);
                let count = attr(tag, "id").and_then(|id| counts.get(id).copied()).unwrap_or(if level > 0 { 1 } else { 0 });
                days.insert(date.to_string(), Day { level, count });
            }
            rest = &rest[close..];
        }
        days
    }
}

// ---------------------------------------------------------------- claude

pub mod claude {
    use super::*;
    use std::sync::LazyLock;

    #[derive(Clone, Debug)]
    pub struct Limit {
        /// "5 hours", "7 days" or a model's name
        pub name: String,
        pub percent: f32,
        /// unix ms, 0 if unknown
        pub resets_at: u64,
    }

    const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
    const TTL_MS: u64 = 5 * 60 * 1000;

    #[derive(Default)]
    struct State {
        busy: bool,
        loaded: bool,
        /// unix ms of the last check; get() checks again after the TTL
        checked: u64,
        limits: Vec<Limit>,
    }

    static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

    fn cache_path() -> PathBuf {
        local_appdata().join(r"YASB\data\ashbornxs.yasbelestia\FrameDashboard\claude-usage\limits.json")
    }

    fn credentials_path() -> PathBuf {
        let home = match std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".claude"),
        };
        home.join(".credentials.json")
    }

    /// (reading, limits). Refreshes in the background when older than 5 min.
    pub fn get() -> (bool, Vec<Limit>) {
        let mut s = lock(&STATE);
        if !s.busy && now_ms().saturating_sub(s.checked) >= TTL_MS {
            start(&mut s);
        }
        (s.busy, s.limits.clone())
    }

    /// Asks for a refresh now (on dashboard open; still honours the 5 min cache).
    pub fn refresh() {
        let mut s = lock(&STATE);
        if !s.busy {
            start(&mut s);
        }
    }

    fn start(s: &mut State) {
        s.busy = true;
        s.checked = now_ms();
        std::thread::spawn(work);
    }

    fn display(key: &str, name: &str) -> String {
        match key {
            "five_hour" => "5 hours".into(),
            "seven_day" => "7 days".into(),
            _ => name.to_string(),
        }
    }

    /// limits.json's entries as the script writes them: {key, name, percent, resetsAt}
    fn from_cache(v: &Value) -> Vec<Limit> {
        v.get("limits")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|l| {
                        Some(Limit {
                            name: display(str_of(l, "key"), str_of(l, "name")),
                            percent: l.get("percent")?.as_f64()? as f32,
                            resets_at: l.get("resetsAt").and_then(Value::as_f64).map_or(0, |v| v.max(0.0) as u64),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Convert-Limit: {key, name, percent, resetsAt} from a reply entry, if it has a numeric utilization/percent.
    fn convert(entry: &Value, key: &str, name: &str) -> Option<Value> {
        let percent = entry.get("utilization").filter(|v| !v.is_null()).or_else(|| entry.get("percent"))?;
        let percent = percent.as_f64()?;
        let reset = entry.get("resets_at").and_then(Value::as_str).and_then(parse_iso_ms).unwrap_or(0);
        Some(serde_json::json!({ "key": key, "name": name, "percent": percent, "resetsAt": reset }))
    }

    fn work() {
        let finish = |limits: Option<Vec<Limit>>| {
            let mut s = lock(&STATE);
            s.busy = false;
            if let Some(l) = limits {
                s.limits = l;
            }
            drop(s);
            crate::host::notify();
        };
        let cached = read_json(&cache_path());
        {
            let mut s = lock(&STATE);
            if !s.loaded {
                s.loaded = true;
                if let Some(c) = &cached {
                    s.limits = from_cache(c);
                }
            }
        }
        // The token stays in this scope; it's only ever put in the Authorization header.
        let token = read_json(&credentials_path()).and_then(|c| {
            let auth = c.get("claudeAiOauth")?;
            let expires = auth.get("expiresAt").and_then(Value::as_f64).unwrap_or(0.0);
            let token = auth.get("accessToken")?.as_str()?.trim().to_string();
            (!token.is_empty()).then_some((token, expires))
        });
        let Some((token, expires)) = token else { return finish(None) };
        let now = now_ms();
        if expires > 0.0 && expires as u64 <= now {
            return finish(None); // sign-in expired: keep the cached limits
        }
        let fetched = cached.as_ref().and_then(|c| c.get("fetchedAt")).and_then(Value::as_f64).unwrap_or(0.0) as u64;
        if fetched <= now && now - fetched < TTL_MS {
            return finish(cached.as_ref().map(from_cache));
        }
        let auth = format!("Bearer {token}");
        drop(token);
        let reply = get_json(USAGE_URL, &[("Authorization", &auth), ("anthropic-beta", "oauth-2025-04-20")]);
        drop(auth);
        let reply = match reply {
            Ok((200, Some(v @ Value::Object(_)))) => v,
            _ => return finish(None), // errors keep the cached limits
        };
        let mut list: Vec<Value> = Vec::new();
        list.extend(reply.get("five_hour").and_then(|e| convert(e, "five_hour", "5-hour")));
        list.extend(reply.get("seven_day").and_then(|e| convert(e, "seven_day", "7-day")));
        if let Some(limits) = reply.get("limits").and_then(Value::as_array) {
            for l in limits {
                let name = l.pointer("/scope/model/display_name").and_then(Value::as_str).unwrap_or("");
                if str_of(l, "kind") == "weekly_scoped" && !name.is_empty() {
                    list.extend(convert(l, "model", name));
                }
            }
        }
        let record = serde_json::json!({ "limits": list, "fetchedAt": now_ms() });
        if let Ok(text) = serde_json::to_string(&record) {
            let _ = write_atomic(&cache_path(), &text);
        }
        finish(Some(from_cache(&record)))
    }
}

// ---------------------------------------------------------------- lyrics

pub mod lyrics {
    use super::*;
    use std::sync::{Arc, LazyLock};

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum State {
        None,
        Loading,
        Ready,
    }

    #[derive(Clone, Debug)]
    pub struct Mark {
        pub time: f64,
        /// char index (not byte) into the line's text
        pub offset: usize,
    }

    #[derive(Clone, Debug)]
    pub struct Line {
        /// seconds, -1 for unsynced
        pub time: f64,
        pub text: String,
        pub marks: Vec<Mark>,
    }

    const CHAR_SECONDS: f64 = 0.11;

    struct Shared {
        key: String,
        state: State,
        lines: Arc<Vec<Line>>,
    }

    static SHARED: LazyLock<Mutex<Shared>> =
        LazyLock::new(|| Mutex::new(Shared { key: String::new(), state: State::None, lines: Default::default() }));

    /// Fetches lyrics for a track if it differs from the last one asked for (duration in seconds, 0 if unknown).
    pub fn request(artist: &str, title: &str, duration: f64) {
        let key = if title.is_empty() { String::new() } else { format!("{artist}|{title}") };
        let mut s = lock(&SHARED);
        if key == s.key {
            return;
        }
        s.key = key.clone();
        s.lines = Default::default();
        if key.is_empty() {
            s.state = State::None;
            drop(s);
            crate::host::notify();
            return;
        }
        s.state = State::Loading;
        drop(s);
        crate::host::notify();
        let url = format!("https://lrclib.net/api/search?track_name={}&artist_name={}", urlencode(title), urlencode(artist));
        std::thread::spawn(move || {
            let results = match get_json(&url, &[]) {
                Ok((200, Some(Value::Array(a)))) => a,
                _ => Vec::new(),
            };
            let lines = choose(results, duration);
            let mut s = lock(&SHARED);
            if s.key != key {
                return; // another track was asked for meanwhile
            }
            s.state = if lines.is_empty() { State::None } else { State::Ready };
            s.lines = Arc::new(lines);
            drop(s);
            crate::host::notify();
        });
    }

    /// Synced lyrics first, then the one closest in length to the track; synced → parse_lrc, plain → unsynced lines.
    fn choose(mut results: Vec<Value>, duration: f64) -> Vec<Line> {
        let text = |r: &Value, k: &str| r.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        let off = |r: &Value| {
            if duration > 0.0 {
                r.get("duration").and_then(Value::as_f64).map_or(f64::INFINITY, |d| (d - duration).abs())
            } else {
                0.0
            }
        };
        results.sort_by(|a, b| {
            let (sa, sb) = (text(a, "syncedLyrics").is_some(), text(b, "syncedLyrics").is_some());
            sb.cmp(&sa).then(off(a).partial_cmp(&off(b)).unwrap_or(std::cmp::Ordering::Equal))
        });
        let Some(best) = results.iter().find(|r| text(r, "syncedLyrics").is_some() || text(r, "plainLyrics").is_some()) else {
            return Vec::new();
        };
        if let Some(synced) = text(best, "syncedLyrics") {
            parse_lrc(&synced)
        } else {
            text(best, "plainLyrics")
                .unwrap_or_default()
                .split('\n')
                .map(|l| Line { time: -1.0, text: l.trim().to_string(), marks: Vec::new() })
                .collect()
        }
    }

    pub fn get() -> (State, std::sync::Arc<Vec<Line>>) {
        let s = lock(&SHARED);
        (s.state, s.lines.clone())
    }

    /// Matches `<open>\d+:\d+(\.\d+)?<close>` at chars[i]: (seconds, index after the tag).
    fn tag_at(chars: &[char], i: usize, open: char, close: char) -> Option<(f64, usize)> {
        if chars.get(i) != Some(&open) {
            return None;
        }
        let digits = |mut j: usize| {
            let start = j;
            while chars.get(j).is_some_and(|c| c.is_ascii_digit()) {
                j += 1;
            }
            (j > start).then_some(j)
        };
        let m_end = digits(i + 1)?;
        if chars.get(m_end) != Some(&':') {
            return None;
        }
        let mut s_end = digits(m_end + 1)?;
        if chars.get(s_end) == Some(&'.') {
            if let Some(f) = digits(s_end + 1) {
                s_end = f;
            }
        }
        if chars.get(s_end) != Some(&close) {
            return None;
        }
        let minutes: f64 = chars[i + 1..m_end].iter().collect::<String>().parse().ok()?;
        let seconds: f64 = chars[m_end + 1..s_end].iter().collect::<String>().parse().ok()?;
        Some((minutes * 60.0 + seconds, s_end + 1))
    }

    /// Synced lyrics: [mm:ss.xx] starts a line (each tag on a raw line emits it); enhanced <mm:ss.xx> word tags
    /// become marks at the char they start at. Lines without a time tag are dropped; sorted by time.
    pub fn parse_lrc(text: &str) -> Vec<Line> {
        let mut lines = Vec::new();
        for raw in text.split('\n') {
            let raw: Vec<char> = raw.chars().collect();
            // body = raw with every [...] removed
            let mut body = Vec::with_capacity(raw.len());
            let mut i = 0;
            while i < raw.len() {
                if raw[i] == '[' {
                    if let Some(close) = raw[i + 1..].iter().position(|&c| c == ']') {
                        i += close + 2;
                        continue;
                    }
                }
                body.push(raw[i]);
                i += 1;
            }
            // word tags → marks
            let mut words: Vec<char> = Vec::with_capacity(body.len());
            let mut marks = Vec::new();
            let mut i = 0;
            while i < body.len() {
                if let Some((time, end)) = tag_at(&body, i, '<', '>') {
                    marks.push(Mark { time, offset: words.len() });
                    i = end;
                } else {
                    words.push(body[i]);
                    i += 1;
                }
            }
            let lead = words.iter().take_while(|c| c.is_whitespace()).count();
            let trail = words[lead..].iter().rev().take_while(|c| c.is_whitespace()).count();
            let kept = &words[lead..words.len() - trail];
            let len = kept.len();
            for m in &mut marks {
                m.offset = m.offset.saturating_sub(lead).min(len);
            }
            let text: String = kept.iter().collect();
            let mut i = 0;
            while i < raw.len() {
                if let Some((time, end)) = tag_at(&raw, i, '[', ']') {
                    lines.push(Line { time, text: text.clone(), marks: marks.clone() });
                    i = end;
                } else {
                    i += 1;
                }
            }
        }
        lines.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
        lines
    }

    /// The current line at time `at` (already delayed by the caller), -1 if none.
    pub fn index(lines: &[Line], at: f64) -> i32 {
        let mut found = -1;
        for (i, l) in lines.iter().enumerate() {
            if l.time < 0.0 || l.time > at {
                break;
            }
            found = i as i32;
        }
        found
    }

    /// Fractional count of characters sung of line `i` at `at`.
    pub fn sung_chars(lines: &[Line], i: usize, at: f64) -> f32 {
        let Some(line) = lines.get(i) else { return 0.0 };
        if line.time < 0.0 {
            return 0.0;
        }
        let length = line.text.chars().count() as f64;
        if !line.marks.is_empty() {
            let mut chars = 0.0;
            for (k, mark) in line.marks.iter().enumerate() {
                if at < mark.time {
                    break;
                }
                let next = line.marks.get(k + 1);
                let end = next.map_or(length, |n| n.offset as f64);
                let offset = mark.offset as f64;
                let span = match next {
                    Some(n) => (n.time - mark.time).max(0.05),
                    None => ((end - offset) * CHAR_SECONDS).max(0.3),
                };
                chars = offset + (end - offset) * ((at - mark.time) / span).min(1.0);
            }
            return chars as f32;
        }
        let gap = match lines.get(i + 1) {
            Some(n) if n.time >= 0.0 => n.time - line.time,
            _ => 4.0,
        };
        let span = (gap * 0.9).min(length * CHAR_SECONDS).max(0.6);
        (length * ((at - line.time) / span).clamp(0.0, 1.0)) as f32
    }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::lyrics::*;
    use super::*;

    #[test]
    fn github_calendar_parsing() {
        let html = r#"<td tabindex="0" style="width: 11px" data-date="2026-08-02" id="contribution-day-component-0-33" data-level="2" role="gridcell" class="ContributionCalendar-day"></td>
<td tabindex="0" data-date="2026-08-03" id="contribution-day-component-1-33" data-level="0" class="ContributionCalendar-day"></td>
<tool-tip id="t1" for="contribution-day-component-0-33" popover="manual" class="sr-only">6 contributions on August 2nd.</tool-tip>
<tool-tip id="t2" for="contribution-day-component-1-33" popover="manual">No contributions on August 3rd.</tool-tip>
<td class="other">x</td>"#;
        let days = super::github::parse(html);
        assert_eq!(days.len(), 2);
        assert_eq!(days["2026-08-02"], super::github::Day { level: 2, count: 6 });
        assert_eq!(days["2026-08-03"], super::github::Day { level: 0, count: 0 });
        let big = super::github::parse(r#"<td data-date="2026-01-01" id="a" data-level="4"></td><tool-tip for="a">1,204 contributions on January 1st.</tool-tip>"#);
        assert_eq!(big["2026-01-01"].count, 1204);
    }

    #[test]
    fn lrc_parsing() {
        let text = "[ar:Someone]\n[00:12.50][01:02.00] Hello  world \r\n[00:05]<00:05.00>  Word <00:06.00>by <00:07.50>word\nno tag\n[bad]x";
        let lines = parse_lrc(text);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].time, 5.0);
        assert_eq!(lines[0].text, "Word by word");
        let offs: Vec<usize> = lines[0].marks.iter().map(|m| m.offset).collect();
        assert_eq!(offs, vec![0, 5, 8]);
        assert_eq!(lines[0].marks[2].time, 7.5);
        assert_eq!(lines[1].time, 12.5);
        assert_eq!(lines[1].text, "Hello  world");
        assert_eq!(lines[2].time, 62.0);
        assert_eq!(lines[2].text, "Hello  world");
        // a lone '[' stays; a 3-part tag isn't a time
        let l = parse_lrc("[01:00.5]a [b");
        assert_eq!((l[0].time, l[0].text.as_str()), (60.5, "a [b"));
        assert!(parse_lrc("[1:2:3]x").is_empty());
    }

    #[test]
    fn lyric_index_and_sung() {
        let lines = parse_lrc("[00:01.00]abcdefghij\n[00:03.00]second\n[00:10.00]<00:10.00>one <00:11.00>two");
        assert_eq!(index(&lines, 0.5), -1);
        assert_eq!(index(&lines, 1.0), 0);
        assert_eq!(index(&lines, 5.0), 1);
        assert_eq!(index(&lines, 99.0), 2);
        // no marks: gap 2 → min(1.8, 1.1)=1.1 → max(0.6) = 1.1 s for 10 chars
        assert!((sung_chars(&lines, 0, 1.55) - 5.0).abs() < 1e-4);
        assert_eq!(sung_chars(&lines, 0, 0.0), 0.0);
        assert_eq!(sung_chars(&lines, 0, 9.0), 10.0);
        // last unmarked line: gap 4 → span max(0.6, min(3.6, 0.66)) = 0.66
        assert!((sung_chars(&lines, 1, 3.33) - 3.0).abs() < 1e-4);
        // marks: "one two", marks at 0 (10 s) and 4 (11 s)
        assert_eq!(sung_chars(&lines, 2, 9.0), 0.0);
        assert!((sung_chars(&lines, 2, 10.5) - 2.0).abs() < 1e-4);
        // last mark: span max(0.3, 3*0.11=0.33) = 0.33
        assert!((sung_chars(&lines, 2, 11.33) - 7.0).abs() < 1e-4);
        let unsynced = vec![Line { time: -1.0, text: "x".into(), marks: vec![] }];
        assert_eq!(index(&unsynced, 5.0), -1);
        assert_eq!(sung_chars(&unsynced, 0, 5.0), 0.0);
        assert_eq!(sung_chars(&unsynced, 3, 5.0), 0.0);
    }

    #[test]
    fn helpers() {
        assert_eq!(urlencode("Guns N' Roses & Co/é"), "Guns%20N'%20Roses%20%26%20Co%2F%C3%A9");
        assert_eq!(weekday(2026, 12, 19), 5); // Saturday
        assert_eq!(parse_iso_ms("1970-01-01T00:00:01Z"), Some(1000));
        assert_eq!(parse_iso_ms("2026-12-19T13:00:00.5+08:00"), Some(1797656400500));
        assert_eq!(weather::fold("Zürich Île"), "zurich ile");
        assert_eq!(weather::condition_key("sunny", false), "clearNight");
        assert_eq!(weather::condition_key(weather::condition(53).0, true), "drizzleDay");
        assert_eq!(weather::condition(1), ("cloudy", "Mainly clear"));
    }

    fn wait<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
        for _ in 0..300 {
            if let Some(v) = f() {
                return v;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("timed out waiting for {what}");
    }

    #[test]
    #[ignore]
    fn live_http() {
        crate::host::notify(); // no UI: must be a no-op
        let (status, body) = super::get("https://api.open-meteo.com/v1/forecast?latitude=0&longitude=0&current=is_day", &[]).unwrap();
        println!("status {status}, {} bytes", body.len());
        assert_eq!(status, 200);
    }

    /// Real locations.json for get() (cache refresh only), then a temp copy for search + set_location.
    #[test]
    #[ignore]
    fn live_weather() {
        let real = local_appdata().join(r"YASB\services\weather\locations.json");
        let before = read_json(&real).map(|v| v["weather"]["name"].clone());
        let f = wait("forecast", || Some(weather::get()).filter(|f| f.ready));
        println!("{f:#?}");
        wait("refresh check", || {
            let _ = weather::get();
            (!weather::busy()).then_some(())
        });
        let after = read_json(&real).unwrap();
        println!("real file: {} updated {}", after["weather"]["name"], after["weather"]["last_updated_ms"]);
        assert_eq!(before, Some(after["weather"]["name"].clone()));

        // search + set_location against a temp copy
        let copy = std::env::temp_dir().join(format!("aspiq-online-test-{}.json", std::process::id()));
        std::fs::copy(&real, &copy).unwrap();
        weather::use_file_for_test(copy.clone());
        weather::search("Kuala");
        let found = wait("search", || Some(weather::results()).filter(|r| !r.is_empty()));
        for p in &found {
            println!("  {} — {}", p.name, p.region);
        }
        weather::search("Kuala, Terengganu");
        let filtered = wait("filtered search", || Some(weather::results()).filter(|r| r.iter().all(|p| p.region.contains("Terengganu")) && !r.is_empty()));
        println!("filtered: {:?}", filtered.iter().map(|p| format!("{} ({})", p.name, p.region)).collect::<Vec<_>>());
        weather::search("Kuala");
        let found = wait("search again", || Some(weather::results()).filter(|r| r.len() == found.len()));
        weather::set_location(0);
        let f = wait("new forecast", || Some(weather::get()).filter(|f| f.ready && f.location == found[0].name));
        println!("after set_location: {} {} {} ({})", f.location, f.temp, f.condition_text, f.condition);
        let saved = read_json(&copy).unwrap();
        println!("copy now: {} / {} {}", saved["weather"]["name"], saved["weather"]["admin1"], saved["weather"]["last_updated_ms"]);
        assert_eq!(saved["weather"]["name"].as_str(), Some(found[0].name.as_str()));
        assert!(saved["weather"]["cached_data"]["current"].is_object());
        let real_after = read_json(&real).unwrap();
        assert_eq!(before, Some(real_after["weather"]["name"].clone()));
        let _ = std::fs::remove_file(&copy);
    }

    #[test]
    #[ignore]
    fn live_holidays() {
        let cc = holidays::country();
        let y = 2026;
        println!("country {cc:?}");
        let list = wait("holidays", || holidays::year(y));
        println!("{cc}-{y}: {} holidays {:?}", list.len(), list.iter().take(5).collect::<Vec<_>>());
        let us = holidays::fetch("US", y).expect("US fetch");
        println!("US-{y} (not cached): {} holidays, first {:?}", us.len(), us.first());
        assert!(!us.is_empty());
    }

    #[test]
    #[ignore]
    fn live_claude() {
        claude::refresh();
        let (_, limits) = wait("claude", || Some(claude::get()).filter(|(r, _)| !r));
        for l in &limits {
            println!("{}: {}% resets {}", l.name, l.percent, l.resets_at);
        }
    }

    #[test]
    #[ignore]
    fn live_lyrics() {
        request("Queen", "Bohemian Rhapsody", 354.0);
        assert_eq!(lyrics::get().0, State::Loading);
        let (state, lines) = wait("lyrics", || Some(lyrics::get()).filter(|(s, _)| *s != State::Loading));
        println!("{state:?}, {} lines", lines.len());
        for l in lines.iter().take(4) {
            println!("  {:7.2} {}", l.time, l.text);
        }
        assert_eq!(state, State::Ready);
        let at = lines[3].time + 0.5;
        println!("index at {at}: {}, sung {}", index(&lines, at), sung_chars(&lines, index(&lines, at) as usize, at));
        request("", "", 0.0);
        assert_eq!(lyrics::get().0, State::None);
    }
}
