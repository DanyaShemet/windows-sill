//! Позначки сповіщень на іконках програм. Програма ставить їх через ITaskbarList3::SetOverlayIcon, а Windows передає
//! вікну з властивості `TaskbandHWND` головного трея. Там стоїть наше вікно: воно запам'ятовує позначку
//! і пересилає все до Explorer. Живе в потоці трея.

use crate::{
    icons,
    tray::explorer_taskbar,
    util::{log, window},
};
use serde::Serialize;
use std::{cell::RefCell, collections::BTreeMap, sync::LazyLock};
use windows::{
    Win32::{
        Foundation::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

const TASKBAND: PCWSTR = w!("TaskbandHWND");
const SET_OVERLAY: u32 = WM_USER + 79;
const SET_OVERLAY_TEXT: u32 = WM_USER + 85;
/// Повідомлення ITaskbarList: активне вікно, прогрес, кнопки мініатюри, позначка.
const FIRST: u32 = WM_USER + 50;
const LAST: u32 = WM_USER + 87;
/// Ним ITaskbarList додає вікно до панелі завдань і Alt+Tab або прибирає звідти (AddTab, DeleteTab).
static SHELL_HOOK: LazyLock<u32> = LazyLock::new(|| unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) });

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Badge {
    /// Позначка, яку намалювала сама програма.
    pub icon: String,
    /// Число з її опису, якщо програма його дала.
    pub count: Option<String>,
}

/// За дескриптором вікна.
pub type Badges = BTreeMap<i64, Badge>;

struct Context {
    listener: Box<dyn Fn(Badges)>,
    receiver: Option<HWND>,
    badges: Badges,
}

thread_local!(static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) });

fn with<R>(f: impl FnOnce(&mut Context) -> R) -> Option<R> {
    CONTEXT.with(|c| c.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn listen(listener: Box<dyn Fn(Badges)>) {
    CONTEXT.set(Some(Context { listener, receiver: None, badges: Badges::new() }));
}

pub fn join(tray: HWND) {
    let joined = window(w!("SillBadges"), wndproc).and_then(|h| unsafe {
        with(|c| c.receiver = Some(h));
        // Програмам із вищими правами Windows інакше не дала б до нас достукатися.
        for message in (FIRST..=LAST).chain([*SHELL_HOOK]) {
            let _ = ChangeWindowMessageFilterEx(h, message, MSGFLT_ALLOW, None);
        }
        SetPropW(tray, TASKBAND, Some(HANDLE(h.0)))
    });
    if let Err(e) = joined {
        log(format!("badges are not available: {e}"));
    }
}

/// Коли вікно зникає, програми самі знаходять вікно Explorer.
pub fn leave() {
    if let Some(Some(h)) = with(|c| c.receiver.take()) {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
    update(Badges::clear);
}

/// Прибирає позначки закритих вікон.
pub fn sweep() {
    update(|b| b.retain(|h, _| unsafe { IsWindow(Some(HWND(*h as isize as *mut _))) }.as_bool()));
}

fn update(change: impl FnOnce(&mut Badges)) {
    with(|c| {
        let before = c.badges.clone();
        change(&mut c.badges);
        if c.badges != before {
            (c.listener)(c.badges.clone());
        }
    });
}

extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if !(FIRST..=LAST).contains(&msg) && msg != *SHELL_HOOK {
        return unsafe { DefWindowProcW(h, msg, wp, lp) };
    }
    let id = wp.0 as i64;
    match msg {
        // Малюємо одразу: програма може знищити оригінал, щойно ми відповімо.
        SET_OVERLAY => {
            let icon = if lp.0 == 0 { None } else { icons::from_icon(HICON(lp.0 as *mut _), false) };
            update(|b| {
                match icon {
                    Some(icon) => {
                        let count = b.get(&id).and_then(|old| old.count.clone());
                        b.insert(id, Badge { icon, count });
                    }
                    None => {
                        b.remove(&id);
                    }
                };
            });
        }
        SET_OVERLAY_TEXT => {
            let count = count(&shared_text(HWND(wp.0 as *mut _), lp));
            update(|b| {
                if let Some(badge) = b.get_mut(&id) {
                    badge.count = count;
                }
            });
        }
        _ => {}
    }
    forward(msg, wp, lp)
}

/// Спільну пам'ять тут виділено для процесу самої програми, тож Explorer прочитає її без копії.
fn forward(msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let mut answer = 0usize;
    unsafe {
        if let Some(taskband) = explorer_taskbar().map(|t| GetPropW(t, TASKBAND)).filter(|h| !h.is_invalid()) {
            SendMessageTimeoutW(HWND(taskband.0), msg, wp, lp, SMTO_ABORTIFHUNG, 2000, Some(&mut answer));
        }
    }
    LRESULT(answer as isize)
}

fn shared_text(sender: HWND, lp: LPARAM) -> String {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(sender, Some(&mut pid));
        if lp.0 == 0 || pid == 0 {
            return String::new();
        }
        let shared = SHLockShared(HANDLE(lp.0 as *mut _), pid) as *const u16;
        if shared.is_null() {
            return String::new();
        }
        let text = PCWSTR(shared).to_string().unwrap_or_default();
        let _ = SHUnlockShared(shared as *const _);
        text
    }
}

/// «3 unread messages» → «3», «99+ new» → «99+».
fn count(text: &str) -> Option<String> {
    let from = text.find(|c: char| c.is_ascii_digit())?;
    let digits = text[from..].bytes().take_while(u8::is_ascii_digit).count();
    let value: u32 = text[from..from + digits].parse().ok()?;
    match value {
        0 => None,
        1..=99 if text[from + digits..].starts_with('+') => Some(format!("{value}+")),
        1..=99 => Some(value.to_string()),
        _ => Some("99+".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_from_description() {
        let of = |s| count(s);
        assert_eq!(of("3 unread messages").as_deref(), Some("3"));
        assert_eq!(of("You have 12 notifications").as_deref(), Some("12"));
        assert_eq!(of("9+ new").as_deref(), Some("9+"));
        assert_eq!(of("250 unread").as_deref(), Some("99+"));
        assert_eq!(of("Unread messages"), None);
        assert_eq!(of("0 unread"), None);
    }
}
