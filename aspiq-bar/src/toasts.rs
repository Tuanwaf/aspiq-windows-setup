// The bar's own notifications (a Pomodoro part ending): queued for the toast drawer, announced with a sound.

use std::sync::Mutex;

#[derive(Clone, Debug)]
pub struct Toast {
    pub title: String,
    pub message: String,
    pub time: i64,
}

static QUEUE: Mutex<Vec<Toast>> = Mutex::new(Vec::new());

pub fn push(title: &str, message: &str) {
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    QUEUE.lock().unwrap().push(Toast { title: title.into(), message: message.into(), time });
    play_sound();
    crate::host::notify();
}

/// Takes the queued toasts.
pub fn take() -> Vec<Toast> {
    std::mem::take(&mut *QUEUE.lock().unwrap())
}

/// YASB's notification sound if it is installed, else the system's.
fn play_sound() {
    use windows::core::HSTRING;
    use windows::Win32::Media::Audio::*;
    let yasb = std::path::PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default()).join(r"YASB\assets\sound\notification01.wav");
    unsafe {
        if yasb.exists() {
            let _ = PlaySoundW(&HSTRING::from(yasb.as_os_str()), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT);
        } else {
            let _ = PlaySoundW(windows::core::w!("SystemNotification"), None, SND_ALIAS | SND_ASYNC);
        }
    }
}
