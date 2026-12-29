//! Повертає терміналу звичайний режим перед завершенням програми, яка малює в ньому на весь екран.
//! Інакше стеження за мишкою лишається ввімкненим, і кожен її рух оболонка отримує як набраний текст.

use windows::{
    Win32::{
        Foundation::*,
        Storage::FileSystem::*,
        System::Console::*,
    },
    core::*,
};

/// Клавіатура, мишка, фокус, вставляння, основний екран замість повноекранного, видимий курсор.
/// `ESC 7` перед виходом із повноекранного лишає курсор на місці, якщо той і не був увімкнений.
pub const RESET: &str = "\x1b[<u\x1b[>4m\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?1004l\x1b[?2004l\x1b[?2031l\x1b[?2026l\x1b7\x1b[?1049l\x1b[?25h\x1b[0m\r\n";

/// Термінал, у якому працює процес Windows. Процес без термінала пропускає.
pub fn restore(pid: u32) {
    unsafe {
        let _ = FreeConsole();
        if AttachConsole(pid).is_err() {
            return;
        }
        if let Ok(out) = CreateFileW(w!("CONOUT$"), GENERIC_READ.0 | GENERIC_WRITE.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) {
            let mut mode = CONSOLE_MODE(0);
            let _ = GetConsoleMode(out, &mut mode);
            let _ = SetConsoleMode(out, mode | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
            let _ = WriteConsoleW(out, &RESET.encode_utf16().collect::<Vec<_>>(), None, None);
            let _ = CloseHandle(out);
        }
        let _ = FreeConsole();
    }
}
