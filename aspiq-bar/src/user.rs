// YASB's Yasb.User (core/services/user/account): the signed-in user's name, account type and picture.

use std::sync::OnceLock;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;

#[derive(Clone, Debug, Default)]
pub struct User {
    pub name: String,
    pub account_type: String,
    pub picture: String,
}

pub fn get() -> &'static User {
    static U: OnceLock<User> = OnceLock::new();
    U.get_or_init(read)
}

fn read() -> User {
    unsafe {
        let name = display_name().filter(|s| !s.is_empty()).or_else(|| login_name()).unwrap_or_default();
        let (sid, admin) = token_info();
        let picture = sid.as_deref().and_then(|s| picture(s)).unwrap_or_else(|| {
            let pd = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
            let p = format!(r"{pd}\Microsoft\User Account Pictures\user-192.png");
            if std::path::Path::new(&p).exists() {
                p
            } else {
                String::new()
            }
        });
        User { name, account_type: if admin { "Administrator".into() } else { "Standard User".into() }, picture }
    }
}

unsafe fn display_name() -> Option<String> {
    use windows::Win32::Security::Authentication::Identity::*;
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    if !GetUserNameExW(NameDisplay, PWSTR(buf.as_mut_ptr()), &mut len).as_bool() {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

unsafe fn login_name() -> Option<String> {
    use windows::Win32::System::WindowsProgramming::GetUserNameW;
    let mut buf = [0u16; 257];
    let mut len = buf.len() as u32;
    GetUserNameW(PWSTR(buf.as_mut_ptr()), &mut len).ok()?;
    Some(String::from_utf16_lossy(&buf[..len.saturating_sub(1) as usize]))
}

/// (the user's SID as a string, whether the token holds the Administrators group, even deny-only under UAC)
unsafe fn token_info() -> (Option<String>, bool) {
    let mut token = HANDLE::default();
    if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
        return (None, false);
    }
    let query = |class: TOKEN_INFORMATION_CLASS| -> Vec<u8> {
        let mut len = 0u32;
        let _ = GetTokenInformation(token, class, None, 0, &mut len);
        let mut buf = vec![0u8; len as usize];
        if GetTokenInformation(token, class, Some(buf.as_mut_ptr() as *mut _), len, &mut len).is_err() {
            buf.clear();
        }
        buf
    };
    let mut sid = None;
    let u = query(TokenUser);
    if !u.is_empty() {
        let tu = &*(u.as_ptr() as *const TOKEN_USER);
        let mut s = PWSTR::null();
        if ConvertSidToStringSidW(tu.User.Sid, &mut s).is_ok() {
            sid = s.to_string().ok();
            let _ = LocalFree(HLOCAL(s.0 as *mut _));
        }
    }
    let mut admin = false;
    let g = query(TokenGroups);
    if !g.is_empty() {
        let mut admins = [0u8; 68];
        let mut size = admins.len() as u32;
        if CreateWellKnownSid(WinBuiltinAdministratorsSid, None, PSID(admins.as_mut_ptr() as *mut _), &mut size).is_ok() {
            let tg = &*(g.as_ptr() as *const TOKEN_GROUPS);
            let groups = std::slice::from_raw_parts(tg.Groups.as_ptr(), tg.GroupCount as usize);
            admin = groups.iter().any(|x| EqualSid(x.Sid, PSID(admins.as_mut_ptr() as *mut _)).is_ok());
        }
    }
    let _ = CloseHandle(token);
    (sid, admin)
}

/// The largest account picture Windows keeps for the user.
unsafe fn picture(sid: &str) -> Option<String> {
    let key: Vec<u16> = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{sid}").encode_utf16().chain(Some(0)).collect();
    let mut k = HKEY::default();
    RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(key.as_ptr()), 0, KEY_READ, &mut k).ok().ok()?;
    let mut best: Option<(u32, String)> = None;
    for size in [1080u32, 448, 424, 240, 208, 192, 96, 64, 48, 40, 32] {
        let name: Vec<u16> = format!("Image{size}").encode_utf16().chain(Some(0)).collect();
        let mut buf = [0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        if RegGetValueW(k, PCWSTR::null(), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len)).is_ok() {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
            let p = String::from_utf16_lossy(&buf[..end]);
            if std::path::Path::new(&p).exists() && best.as_ref().map_or(true, |b| size > b.0) {
                best = Some((size, p));
            }
        }
    }
    let _ = RegCloseKey(k);
    best.map(|b| b.1)
}

/// Seconds since boot.
pub fn uptime() -> u64 {
    unsafe { windows::Win32::System::SystemInformation::GetTickCount64() / 1000 }
}

/// Runs a power action the way YASB's PowerSession does.
pub fn run(action: &str) {
    let sh = |args: &[&str]| crate::win::spawn("shutdown.exe", args);
    match action {
        "lock" => crate::win::spawn("rundll32.exe", &["user32.dll,LockWorkStation"]),
        "signout" => sh(&["/l"]),
        "sleep" => unsafe {
            enable_shutdown_privilege();
            let _ = windows::Win32::System::Power::SetSuspendState(false, false, false);
        },
        "hibernate" => sh(&["/h"]),
        "restart" => sh(&["/r", "/t", "0"]),
        "shutdown" => sh(&["/s", "/hybrid", "/t", "0"]),
        "force_restart" => sh(&["/r", "/f", "/t", "0"]),
        "force_shutdown" => sh(&["/s", "/f", "/t", "0"]),
        _ => {}
    }
}

unsafe fn enable_shutdown_privilege() {
    let mut token = HANDLE::default();
    if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token).is_err() {
        return;
    }
    let mut luid = LUID::default();
    let name: Vec<u16> = "SeShutdownPrivilege".encode_utf16().chain(Some(0)).collect();
    if LookupPrivilegeValueW(PCWSTR::null(), PCWSTR(name.as_ptr()), &mut luid).is_ok() {
        let tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }] };
        let _ = AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None);
    }
    let _ = CloseHandle(token);
}
