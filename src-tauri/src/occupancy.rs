//! Чи заходить якесь вікно в зону плаваючих блоків. Тоді смуга стає суцільною.

use windows::{
    Win32::{Foundation::*, Graphics::Dwm::*, UI::{Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState}, WindowsAndMessaging::*}},
    core::BOOL,
};

fn overlap(a: RECT, b: RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

pub fn touches(window: RECT, monitor: RECT, zone: i32) -> bool {
    overlap(window, RECT { bottom: monitor.top + zone, ..monitor })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct DockState {
    /// Вікно займає місце дока: він ховається за нижній край.
    pub covered: bool,
    /// Вікно заходить під верхню смугу: острів не розкривається.
    pub top: bool,
    /// Розгорнуте вікно закриває весь стіл: віджети нічого не вимірюють.
    pub desktop_hidden: bool,
    /// Гра чи відео на весь екран: дока немає зовсім.
    pub fullscreen: bool,
}

/// Гра чи відео: вікно без заголовка займає весь монітор і стоїть зверху або активне.
/// Над активною грою можуть з'являтися накладки, як-от оверлей Discord. Якби смуга тоді повернулася, гра б згорнулася.
pub fn fullscreen(windows: &[AppWindow], monitor: RECT) -> bool {
    let fills = |w: &AppWindow| w.bare && (w.rect == monitor || w.exclusive && overlap(w.rect, monitor));
    windows.iter().any(|w| w.active && fills(w)) || windows.iter().find(|w| overlap(w.rect, monitor)).is_some_and(fills)
}

pub fn dock_state(windows: &[AppWindow], monitor: RECT, size: (i32, i32), top: i32) -> DockState {
    let middle = (monitor.left + monitor.right) / 2;
    let zone = RECT { left: middle - size.0 / 2, right: middle + size.0 / 2, top: monitor.bottom - size.1, bottom: monitor.bottom };
    DockState { covered: windows.iter().any(|w| overlap(w.rect, zone)), top: windows.iter().any(|w| touches(w.rect, monitor, top)), desktop_hidden: windows.iter().any(|w| w.maximized && overlap(w.rect, monitor)), fullscreen: fullscreen(windows, monitor) }
}

pub struct AppWindow {
    /// Видимі межі.
    pub rect: RECT,
    /// Без заголовка: лише таке вікно на весь монітор є повноекранним, а не розгорнутим.
    pub bare: bool,
    pub maximized: bool,
    pub active: bool,
    /// Гра сама керує екраном. Коли вона міняє роздільну здатність, межі вікна й монітора якийсь час не збігаються.
    pub exclusive: bool,
}

/// Звичайні вікна програм, згори донизу.
pub fn app_windows() -> Vec<AppWindow> {
    extern "system" fn push(h: HWND, out: LPARAM) -> BOOL {
        if let Some(w) = app_window(h) {
            unsafe { (*(out.0 as *mut Vec<AppWindow>)).push(w) };
        }
        TRUE
    }
    let mut out = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(push), LPARAM(&raw mut out as isize));
    }
    out
}

pub fn is_app_window(h: HWND) -> bool {
    app_window(h).is_some()
}

fn app_window(h: HWND) -> Option<AppWindow> {
    unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return None;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        // Tool-вікна, зокрема наші смуги, і прозорі для миші накладки програмами не вважаємо.
        if ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_TRANSPARENT) {
            return None;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &raw mut cloaked as *mut _, 4);
        if cloaked != 0 {
            return None;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(h, &mut class) as usize;
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&String::from_utf16_lossy(&class[..n]).as_str()) {
            return None;
        }
        let mut r = RECT::default();
        DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &raw mut r as *mut _, size_of::<RECT>() as u32).ok()?;
        let bare = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0;
        let active = GetForegroundWindow() == h;
        let exclusive = active && bare && SHQueryUserNotificationState().is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN);
        (r.right - r.left > 1 && r.bottom - r.top > 1).then_some(AppWindow { rect: r, bare, maximized: IsZoomed(h).as_bool(), active, exclusive })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: RECT = RECT { left: -336, top: -1440, right: 3104, bottom: 0 };

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn dock_hides_only_when_its_place_is_taken() {
        let state = |rect, bare| dock_state(&[AppWindow { rect, bare, maximized: false, active: false, exclusive: false }], MONITOR, (900, 92), 58);
        assert_eq!(state(r(-336, -1440, 300, 0), false), DockState { top: true, ..Default::default() });
        assert_eq!(state(r(1000, -900, 2000, -92), false), DockState::default());
        assert_eq!(state(r(1000, -900, 2000, -91), false), DockState { covered: true, ..Default::default() });
        // Розгорнуте вікно без смуги має ті самі межі, що й повноекранне, але зберігає заголовок.
        assert_eq!(state(MONITOR, false), DockState { covered: true, top: true, ..Default::default() });
        assert_eq!(state(MONITOR, true), DockState { covered: true, top: true, fullscreen: true, ..Default::default() });
    }

    #[test]
    fn overlay_above_a_game_does_not_bring_the_bar_back() {
        let game = |active| AppWindow { rect: MONITOR, bare: true, maximized: false, active, exclusive: false };
        let overlay = || AppWindow { rect: r(0, -1400, 300, -1300), bare: true, maximized: false, active: false, exclusive: false };
        assert!(fullscreen(&[overlay(), game(true)], MONITOR));
        // Користувач перейшов до іншого вікна над грою.
        assert!(!fullscreen(&[AppWindow { active: true, ..overlay() }, game(false)], MONITOR));
        // Гра з іншою роздільною здатністю.
        let smaller = |exclusive| AppWindow { rect: r(-336, -1440, 1584, -360), exclusive, ..game(true) };
        assert!(fullscreen(&[overlay(), smaller(true)], MONITOR));
        assert!(!fullscreen(&[smaller(false)], MONITOR));
    }

    #[test]
    fn maximized_window_touches() {
        assert!(touches(r(-336, -1396, 3104, 0), MONITOR, 58));
    }

    #[test]
    fn window_below_zone_does_not_touch() {
        assert!(!touches(r(0, -1382, 800, -500), MONITOR, 58));
        assert!(touches(r(0, -1383, 800, -500), MONITOR, 58));
    }

    #[test]
    fn window_on_monitor_above_or_beside_does_not_touch() {
        assert!(!touches(r(0, 0, 800, 600), MONITOR, 58));
        assert!(!touches(r(3104, -1440, 4000, -900), MONITOR, 58));
    }
}
