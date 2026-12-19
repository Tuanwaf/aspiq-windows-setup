// Local calendar dates as day numbers (days since 1970-01-01), "yyyy-MM-dd" keys, and Windows-locale formatting.

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Globalization::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

pub fn from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 0 = Monday .. 6 = Sunday
pub fn weekday(z: i64) -> u32 {
    (z + 3).rem_euclid(7) as u32
}

pub fn today() -> i64 {
    let t = unsafe { GetLocalTime() };
    from_civil(t.wYear as i64, t.wMonth as u32, t.wDay as u32)
}

pub fn key(z: i64) -> String {
    let (y, m, d) = civil(z);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn parse(k: &str) -> Option<i64> {
    let mut it = k.split('-');
    let y = it.next()?.parse().ok()?;
    let m = it.next()?.parse().ok()?;
    let d = it.next()?.parse().ok()?;
    Some(from_civil(y, m, d))
}

fn st(z: i64) -> SYSTEMTIME {
    let (y, m, d) = civil(z);
    SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDay: d as u16, wDayOfWeek: ((weekday(z) + 1) % 7) as u16, ..Default::default() }
}

fn date_fmt(t: &SYSTEMTIME, picture: &str) -> String {
    let p = HSTRING::from(picture);
    let mut buf = [0u16; 128];
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(t), PCWSTR(p.as_ptr()), Some(&mut buf), PCWSTR::null()) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

fn time_fmt(t: &SYSTEMTIME, picture: &str) -> String {
    let p = HSTRING::from(picture);
    let mut buf = [0u16; 64];
    let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_FORMAT_FLAGS(0), Some(t), PCWSTR(p.as_ptr()), Some(&mut buf)) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

/// A day in a Windows date picture ("ddd, d MMM", "MMMM yyyy").
pub fn format(z: i64, picture: &str) -> String {
    date_fmt(&st(z), picture)
}

/// Milliseconds since 1970 as local "d MMM, HH:mm".
pub fn format_ms(ms: f64) -> String {
    let ft = (ms.max(0.0) as u64) * 10_000 + 116_444_736_000_000_000;
    let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&f, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut local);
    }
    format!("{}, {}", date_fmt(&local, "d MMM"), time_fmt(&local, "HH:mm"))
}

fn locale(lc: u32) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), lc, Some(&mut buf)) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

/// The locale's first day of the week, 0 = Monday.
pub fn first_weekday() -> u32 {
    locale(LOCALE_IFIRSTDAYOFWEEK).parse().unwrap_or(0)
}

/// Short day name, 0 = Monday.
pub fn day_short(d: u32) -> String {
    locale(LOCALE_SABBREVDAYNAME1 + d)
}

#[cfg(test)]
mod tests {
    #[test]
    fn roundtrip() {
        let z = super::from_civil(2026, 12, 19);
        assert_eq!(super::civil(z), (2026, 12, 19));
        assert_eq!(super::weekday(z), 5); // a Saturday
        assert_eq!(super::key(z + 13), "2027-01-01");
    }
}
