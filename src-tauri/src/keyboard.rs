//! Ctrl+Alt+Shift+T переносить фокус клавіатури в смугу. Win та її комбінації лишаються за Windows.

use crate::util::log;
use std::thread;
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};

pub fn start(focus_bar: impl Fn() + Send + 'static) {
    thread::spawn(move || unsafe {
        if let Err(e) = RegisterHotKey(None, 1, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, u32::from(VK_T.0)) {
            log(format!("bar shortcut is not available: {e}"));
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                focus_bar();
            }
        }
    });
}
