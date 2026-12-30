//! Відкриті програми: список вікон, згрупований за програмою, і дії з вікнами. Окремий потік.

use crate::{
    icons,
    util::{log, process_path, text, window},
};
use serde::Serialize;
use std::{cell::RefCell, collections::HashMap, path::Path, thread};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        Storage::{EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_AppUserModel_RelaunchCommand, PKEY_FileDescription}, Packaging::Appx::*},
        System::{Com::*, Threading::*},
        UI::{
            Accessibility::*,
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            Shell::{PropertiesSystem::*, *},
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

const TIMER_REFRESH: usize = 1;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Window {
    pub id: i64,
    pub title: String,
    pub minimized: bool,
    #[serde(skip)]
    pub monitor: RECT,
    /// Місце в порядку накладання: 0 згори.
    #[serde(skip)]
    pub order: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub windows: Vec<Window>,
    /// Вікно програми, яке зараз активне.
    pub active: Option<i64>,
    /// Вікно, яке відкриє клік по іконці.
    pub recent: i64,
}

/// Згорнуте вікно відкриваємо лише тоді, коли інших немає.
fn recent(windows: &[Window]) -> Option<i64> {
    windows.iter().min_by_key(|w| (w.minimized, w.order)).map(|w| w.id)
}

/// Програми, що мають вікна на цьому моніторі.
pub fn on_monitor(apps: &[App], monitor: RECT) -> Vec<App> {
    apps.iter()
        .filter_map(|a| {
            let windows: Vec<Window> = a.windows.iter().filter(|w| w.monitor == monitor).cloned().collect();
            let recent = recent(&windows)?;
            Some(App { active: a.active.filter(|id| windows.iter().any(|w| w.id == *id)), recent, windows, ..a.clone() })
        })
        .collect()
}

struct Context {
    main: HWND,
    listener: Box<dyn Fn(Vec<App>)>,
    apps: Vec<App>,
    known: HashMap<String, (String, Option<String>)>,
    /// Чи є AppUserModelID серед установлених програм.
    installed: HashMap<String, bool>,
    foreground: i64,
}

thread_local!(static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) });

pub fn start(listener: impl Fn(Vec<App>) + Send + 'static) {
    thread::spawn(move || {
        if let Err(e) = run(Box::new(listener)) {
            log(format!("open apps are not available: {e}"));
        }
    });
}

fn run(listener: Box<dyn Fn(Vec<App>)>) -> Result<()> {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let main = window(w!("SillTasks"), wndproc)?;
        CONTEXT.set(Some(Context { main, listener, apps: Vec::new(), known: HashMap::new(), installed: HashMap::new(), foreground: 0 }));
        for (from, to) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ] {
            SetWinEventHook(from, to, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT);
        }
        SetTimer(Some(main), TIMER_REFRESH, 1, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    unsafe {
        if GetAncestor(hwnd, GA_ROOT) != hwnd && IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        thread_local!(static PENDING: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) });
        // Заголовки терміналів і рух вікон дають сотні подій: оновлюємо не частіше, ніж раз на 80 мс.
        if PENDING.get().is_none_or(|t| t.elapsed().as_millis() >= 70) {
            PENDING.set(Some(std::time::Instant::now()));
            CONTEXT.with(|c| {
                if let Ok(c) = c.try_borrow() && let Some(c) = c.as_ref() {
                    SetTimer(Some(c.main), TIMER_REFRESH, 80, None);
                }
            });
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_TIMER {
            let _ = KillTimer(Some(hwnd), wp.0);
            // Запити до оболонки можуть крутити цикл повідомлень, тож повторний вхід пропускаємо.
            CONTEXT.with(|c| {
                if let Ok(mut c) = c.try_borrow_mut() && let Some(c) = c.as_mut() {
                    refresh(c);
                }
            });
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

// ---------- список ----------

fn refresh(c: &mut Context) {
    let front = unsafe { GetForegroundWindow() };
    if !ours(front) {
        c.foreground = unsafe { GetAncestor(front, GA_ROOTOWNER) }.0 as i64;
    }
    let mut found: Vec<(String, Window)> = Vec::new();
    for (order, h) in top_windows().into_iter().filter(|h| is_app_window(*h)).enumerate() {
        let Some(id) = app_id(h, &mut c.installed) else { continue };
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info);
        }
        let window = Window { id: h.0 as i64, title: title(h), minimized: unsafe { IsIconic(h) }.as_bool(), monitor: info.rcMonitor, order };
        found.push((id, window));
    }
    let mut next = Vec::new();
    // Порядок програм і вікон сталий: нові додаються в кінець.
    for old in &c.apps {
        let mut mine: Vec<Window> = found.extract_if(.., |(id, _)| *id == old.id).map(|(_, w)| w).collect();
        if mine.is_empty() {
            continue;
        }
        mine.sort_by_key(|w| old.windows.iter().position(|o| o.id == w.id).unwrap_or(usize::MAX));
        next.push(App { windows: mine, ..old.clone() });
    }
    // Під час старту знизу вгору, щоб найдавніша програма стояла першою.
    for (id, window) in found.into_iter().rev() {
        if let Some(app) = next.iter_mut().find(|a| a.id == id) {
            app.windows.push(window);
            continue;
        }
        let (name, icon) = c.known.entry(id.clone()).or_insert_with(|| describe_window(&id, window.id)).clone();
        next.push(App { id, name, icon, windows: vec![window], active: None, recent: 0 });
    }
    for app in &mut next {
        app.active = app.windows.iter().map(|w| w.id).find(|id| *id == c.foreground);
        app.recent = recent(&app.windows).unwrap_or_default();
    }
    if next != c.apps {
        c.apps = next;
        (c.listener)(c.apps.clone());
    }
}

fn top_windows() -> Vec<HWND> {
    extern "system" fn push(h: HWND, out: LPARAM) -> BOOL {
        unsafe { (*(out.0 as *mut Vec<HWND>)).push(h) };
        TRUE
    }
    let mut out = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(push), LPARAM(&raw mut out as isize));
    }
    out
}

/// Наша смуга фокусу мати не повинна, але якщо отримала, активною лишається попередня програма.
fn ours(h: HWND) -> bool {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        pid == std::process::id() && GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0
    }
}

/// Ті самі правила, що в рідної панелі завдань.
fn is_app_window(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 {
            return false;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if !ex.contains(WS_EX_APPWINDOW) && (owned || ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE)) {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &raw mut cloaked as *mut _, 4);
        if cloaked != 0 {
            return false;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(h, &mut class) as usize;
        !["Progman", "WorkerW", "Windows.UI.Core.CoreWindow"].contains(&String::from_utf16_lossy(&class[..n]).as_str())
    }
}

fn title(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

/// Програма з Microsoft Store: вікно її не називає, а процес знає.
pub fn packaged_id(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut id = [0u16; APPLICATION_USER_MODEL_ID_MAX_LENGTH as usize];
        let mut len = id.len() as u32;
        let found = GetApplicationUserModelId(process, &mut len, Some(PWSTR(id.as_mut_ptr())));
        let _ = CloseHandle(process);
        // Довжина враховує нуль наприкінці.
        found.is_ok().then(|| String::from_utf16_lossy(&id[..len as usize - 1]))
    }
}

/// AppUserModelID вікна або його процесу, а без нього шлях до програми.
fn app_id(h: HWND, installed: &mut HashMap<String, bool>) -> Option<String> {
    unsafe {
        let store = SHGetPropertyStoreForWindow::<IPropertyStore>(h).ok();
        let property = |key| store.as_ref().and_then(|s| s.GetValue(key).ok()).map(|v| v.to_string()).unwrap_or_default();
        let own = property(&PKEY_AppUserModel_ID);
        if !own.is_empty() {
            let known = *installed.entry(own.clone()).or_insert_with(|| icons::shell_item(&format!("shell:AppsFolder\\{own}")).is_some());
            // Steam називає вікно Valve.Steam.Client, а серед установлених програм він записаний за шляхом.
            let program = if known { None } else { relaunch_path(&property(&PKEY_AppUserModel_RelaunchCommand)).filter(|p| Path::new(p).is_file()) };
            return Some(program.unwrap_or(own));
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if let Some(id) = packaged_id(pid) {
            return Some(id);
        }
        let path = process_path(pid)?;
        // Вікна Провідника не мають AppUserModelID, а серед установлених програм він є.
        let explorer = Path::new(&path).file_name().is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"));
        Some(if explorer { "Microsoft.Windows.Explorer".into() } else { path })
    }
}

/// Шлях із команди повторного запуску. Команда з параметрами відкриває не саму програму, а, наприклад, профіль браузера.
fn relaunch_path(command: &str) -> Option<String> {
    let path = command.trim().trim_matches('"');
    (Path::new(path).is_absolute() && !path.contains('"') && path.to_ascii_lowercase().ends_with(".exe")).then(|| path.into())
}

/// Chrome з окремою текою профілю має AppUserModelID, якого Windows не знає: тоді беремо назву й іконку файлу програми.
fn describe_window(id: &str, window: i64) -> (String, Option<String>) {
    let (name, icon) = describe(id);
    if !name.is_empty() && icon.is_some() {
        return (name, icon);
    }
    let (file_name, file_icon) = window_path(window).map(|p| describe(&p)).unwrap_or_default();
    (if name.is_empty() { file_name } else { name }, icon.or(file_icon))
}

/// Назва й іконка за AppUserModelID або шляхом.
pub fn describe(id: &str) -> (String, Option<String>) {
    let by_path = Path::new(id).is_absolute();
    let item = icons::shell_item(&if by_path { id.to_string() } else { format!("shell:AppsFolder\\{id}") });
    let Some(item) = item else { return (String::new(), None) };
    let name = unsafe {
        let described = if by_path { item.cast::<IShellItem2>().and_then(|i| i.GetString(&PKEY_FileDescription)) } else { item.GetDisplayName(SIGDN_NORMALDISPLAY) };
        described.map(text).unwrap_or_default()
    };
    let name = if name.is_empty() { Path::new(id).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() } else { name };
    let icon = if by_path { icons::from_file(id) } else { None };
    (name, icon.or_else(|| icons::from_item(&item)))
}

// ---------- дії ----------

fn handle(id: i64) -> HWND {
    HWND(id as isize as *mut _)
}

/// Клік отримує процес WebView2, а не ми. Порожня подія миші робить нас джерелом останнього вводу,
/// і Windows дозволяє змінити активне вікно.
pub fn take_foreground_right() {
    let input = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

/// Натискає Win+D: Windows сама ховає всі вікна, а вдруге повертає їх на місця.
pub fn toggle_desktop() {
    let key = |key, flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() } } };
    let down = KEYBD_EVENT_FLAGS(0);
    let keys = [key(VK_LWIN, KEYEVENTF_EXTENDEDKEY), key(VK_D, down), key(VK_D, KEYEVENTF_KEYUP), key(VK_LWIN, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)];
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
}

/// Файл процесу, якому належить вікно.
pub fn window_path(id: i64) -> Option<String> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(handle(id), Some(&mut pid)) };
    process_path(pid)
}

pub fn activate(id: i64) {
    unsafe {
        let h = handle(id);
        if IsIconic(h).as_bool() {
            // ShowWindow не діє на вікна програм з правами адміністратора, як-от диспетчера завдань.
            system_command(id, SC_RESTORE);
        }
        take_foreground_right();
        let _ = SetForegroundWindow(GetLastActivePopup(h));
    }
}

fn system_command(id: i64, command: u32) {
    unsafe {
        let _ = PostMessageW(Some(handle(id)), WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(0));
    }
}

pub fn minimize(id: i64) {
    system_command(id, SC_MINIMIZE);
}

pub fn close(id: i64) {
    system_command(id, SC_CLOSE);
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: RECT = RECT { left: 0, top: 0, right: 100, bottom: 100 };
    const RIGHT: RECT = RECT { left: 100, top: 0, right: 200, bottom: 100 };

    fn window(id: i64, monitor: RECT, order: usize, minimized: bool) -> Window {
        Window { id, title: String::new(), minimized, monitor, order }
    }

    #[test]
    fn each_monitor_gets_its_own_windows() {
        let app = App {
            id: "a".into(),
            name: "A".into(),
            icon: None,
            windows: vec![window(1, LEFT, 0, true), window(2, LEFT, 5, false), window(3, RIGHT, 1, false)],
            active: Some(3),
            recent: 0,
        };
        let left = on_monitor(std::slice::from_ref(&app), LEFT);
        assert_eq!(left[0].windows.iter().map(|w| w.id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!((left[0].recent, left[0].active), (2, None));
        assert_eq!(on_monitor(&[app], RIGHT)[0].active, Some(3));
    }

    #[test]
    fn relaunch_command_names_a_program_only_without_arguments() {
        assert_eq!(relaunch_path("D:\\steam\\steam.exe").as_deref(), Some("D:\\steam\\steam.exe"));
        assert_eq!(relaunch_path("\"C:\\My App\\app.exe\"").as_deref(), Some("C:\\My App\\app.exe"));
        assert_eq!(relaunch_path("\"C:\\chrome.exe\" --profile-directory=Default"), None);
        assert_eq!(relaunch_path(""), None);
    }

    #[test]
    fn click_shows_the_last_used_window() {
        assert_eq!(recent(&[window(1, LEFT, 0, true), window(2, LEFT, 5, false), window(3, RIGHT, 1, false)]), Some(3));
        assert_eq!(recent(&[window(1, LEFT, 4, true), window(2, LEFT, 2, true)]), Some(2));
    }
}
