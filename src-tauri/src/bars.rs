//! Резервування місця під смугу. Кожен монітор має невидиме вікно AppBar, а саму смугу малює Tauri.
//! Усе живе в окремому потоці з власним циклом повідомлень.

use crate::{
    occupancy::{DockState, app_windows, dock_state, fullscreen, is_app_window, touches},
    recovery,
    tray::explorer_taskbar,
    util::log,
};
use serde::Serialize;
use std::{
    cell::RefCell,
    sync::{
        OnceLock,
        atomic::{AtomicIsize, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Accessibility::*, HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// Висота, яку смуга резервує, і нижній край плаваючих блоків, у CSS-пікселях.
const BAR: i32 = 36;
const FLOATING_ZONE: i32 = 58;
/// Місце, де стоїть док: найбільша ширина й висота з відступом.
const DOCK_ZONE: (i32, i32) = (720, 68);

const CLASS: PCWSTR = w!("SillBarReserve");
const WM_APPBAR: u32 = WM_APP + 1;
const WM_CONFIGURE: u32 = WM_APP + 2;
const TIMER_OCCUPANCY: usize = 1;
const TIMER_REBUILD: usize = 2;
const TIMER_VERIFY: usize = 3;
const TIMER_EXPLORER: usize = 4;
const VERIFY_ATTEMPTS: u32 = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct BarState {
    /// Трей і системна частина є лише на основному моніторі.
    pub primary: bool,
    pub solid: bool,
    pub fullscreen: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct BarPlace {
    pub primary: bool,
    pub monitor: RECT,
    pub scale: f64,
}

pub trait Listener: Send + 'static {
    /// Набір моніторів змінився, індекс у списку є номером смуги.
    fn places(&self, places: Vec<BarPlace>);
    fn state(&self, index: usize, state: BarState);
    /// Основний монітор. Приходить і тоді, коли смугу вимкнено.
    fn primary(&self, place: BarPlace);
    fn dock(&self, state: DockState);
}

struct Reserve {
    hwnd: HWND,
    monitor: HMONITOR,
    state: BarState,
}

struct Context {
    main: HWND,
    listener: Box<dyn Listener>,
    reserves: Vec<Reserve>,
    enabled: bool,
    attempts: u32,
    explorer: Option<HWND>,
    dock: Option<DockState>,
}

thread_local!(static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) });

fn with<R>(f: impl FnOnce(&mut Context) -> R) -> Option<R> {
    // Explorer відповідає синхронно, тож віконна процедура може увійти повторно: тоді пропускаємо.
    CONTEXT.with(|c| c.try_borrow_mut().ok()?.as_mut().map(f))
}

pub struct Bars {
    main: isize,
    thread: Option<JoinHandle<()>>,
}

impl Bars {
    pub fn start(listener: impl Listener) -> Result<Self> {
        let (send, receive) = mpsc::channel();
        let thread = thread::spawn(move || run(Box::new(listener), send));
        let main = receive.recv().map_err(|_| Error::from(E_FAIL))??;
        Ok(Self { main, thread: Some(thread) })
    }

    pub fn configure(&self, enabled: bool) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.main as *mut _)), WM_CONFIGURE, WPARAM(enabled as usize), LPARAM(0));
        }
    }

    /// Знімає резервування й чекає завершення потоку.
    pub fn stop(&mut self) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.main as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

// ---------- монітори ----------

pub fn monitors() -> Vec<HMONITOR> {
    extern "system" fn push(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        unsafe { (*(out.0 as *mut Vec<HMONITOR>)).push(m) };
        TRUE
    }
    unsafe {
        // Процеси --guard і --restore не проходять через Tauri, а координати потрібні фізичні.
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut out = Vec::new();
        let _ = EnumDisplayMonitors(None, None, Some(push), LPARAM(&raw mut out as isize));
        out
    }
}

pub fn monitor_info(m: HMONITOR) -> MONITORINFO {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(m, &mut info);
    }
    info
}

fn is_primary(m: HMONITOR) -> bool {
    monitor_info(m).dwFlags & MONITORINFOF_PRIMARY != 0
}

fn dpi(m: HMONITOR) -> i32 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x as i32
}

fn px(css: i32, m: HMONITOR) -> i32 {
    (css * dpi(m) + 48) / 96
}

// ---------- AppBar ----------

fn send(message: u32, d: &mut APPBARDATA) {
    unsafe { SHAppBarMessage(message, d) };
}

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, uCallbackMessage: WM_APPBAR, ..Default::default() }
}

fn place(hwnd: HWND, monitor: HMONITOR) {
    let full = monitor_info(monitor).rcMonitor;
    let mut d = data(hwnd);
    d.uEdge = ABE_TOP;
    d.rc = RECT { bottom: full.top + px(BAR, monitor), ..full };
    send(ABM_QUERYPOS, &mut d);
    d.rc.bottom = d.rc.top + px(BAR, monitor);
    let mut now = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut now);
    }
    // Кожен ABM_SETPOS будить решту смуг. Без цієї перевірки вони безкінечно переставляють одна одну.
    if now == d.rc {
        return;
    }
    send(ABM_SETPOS, &mut d);
    let r = d.rc;
    unsafe {
        let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOZORDER);
    }
}

fn reserve(monitor: HMONITOR) -> Result<Reserve> {
    let at = monitor_info(monitor).rcMonitor;
    // Explorer визначає монітор за положенням вікна під час реєстрації, тому створюємо його одразу там.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, w!(""), WS_POPUP, at.left, at.top, 1, 1,
            None, None, Some(GetModuleHandleW(None)?.into()), None,
        )?
    };
    send(ABM_NEW, &mut data(hwnd));
    place(hwnd, monitor);
    Ok(Reserve { hwnd, monitor, state: BarState { primary: is_primary(monitor), ..Default::default() } })
}

fn release(reserves: Vec<Reserve>) {
    for r in reserves {
        send(ABM_REMOVE, &mut data(r.hwnd));
        unsafe {
            let _ = DestroyWindow(r.hwnd);
        }
    }
}

fn rebuild() {
    release(with(|c| std::mem::take(&mut c.reserves)).unwrap_or_default());
    let mut reserves = Vec::new();
    if with(|c| c.enabled) == Some(true) {
        for m in monitors() {
            match reserve(m) {
                Ok(r) => reserves.push(r),
                Err(e) => log(format!("bar was not reserved: {e}")),
            }
        }
    }
    with(|c| {
        if let Some(m) = monitors().into_iter().find(|m| is_primary(*m)) {
            c.listener.primary(BarPlace { primary: true, monitor: monitor_info(m).rcMonitor, scale: dpi(m) as f64 / 96.0 });
        }
        c.listener.places(reserves.iter().map(|r| BarPlace { primary: r.state.primary, monitor: monitor_info(r.monitor).rcMonitor, scale: dpi(r.monitor) as f64 / 96.0 }).collect());
        c.reserves = reserves;
        c.attempts = 0;
        unsafe { SetTimer(Some(c.main), TIMER_VERIFY, 1500, None) };
    });
    update_occupancy();
}

fn verify() {
    with(|c| unsafe {
        let missing = c.reserves.iter().any(|r| {
            let i = monitor_info(r.monitor);
            i.rcWork.top < i.rcMonitor.top + px(BAR, r.monitor)
        });
        if !missing || c.attempts >= VERIFY_ATTEMPTS {
            let _ = KillTimer(Some(c.main), TIMER_VERIFY);
            if missing {
                log("space for the bar is still not reserved, giving up");
            }
            return;
        }
        c.attempts += 1;
        log(format!("space for the bar is missing, attempt {}", c.attempts));
        for r in &c.reserves {
            let i = monitor_info(r.monitor);
            if i.rcWork.top < i.rcMonitor.top + px(BAR, r.monitor) {
                let at = i.rcMonitor;
                send(ABM_REMOVE, &mut data(r.hwnd));
                let _ = SetWindowPos(r.hwnd, None, at.left, at.top, 1, 1, SWP_NOACTIVATE | SWP_NOZORDER);
                send(ABM_NEW, &mut data(r.hwnd));
                place(r.hwnd, r.monitor);
            }
        }
    });
}

fn change(f: impl Fn(&Reserve, &mut BarState)) {
    with(|c| {
        for (i, r) in c.reserves.iter_mut().enumerate() {
            let mut next = r.state;
            f(r, &mut next);
            if next != r.state {
                r.state = next;
                c.listener.state(i, next);
            }
        }
    });
}

fn update_occupancy() {
    keep_above_desktop();
    let windows = app_windows();
    change(|r, s| {
        let monitor = monitor_info(r.monitor).rcMonitor;
        s.solid = windows.iter().any(|w| touches(w.rect, monitor, px(FLOATING_ZONE, r.monitor)));
        // Сигналу Explorer про повноекранну програму не довіряємо: за неї він приймав і наше вікно з віджетами.
        s.fullscreen = fullscreen(&windows, monitor);
    });
    let Some(m) = monitors().into_iter().find(|m| is_primary(*m)) else { return };
    let state = dock_state(&windows, monitor_info(m).rcMonitor, (px(DOCK_ZONE.0, m), px(DOCK_ZONE.1, m)), px(FLOATING_ZONE, m));
    with(|c| {
        if c.dock.replace(state) != Some(state) {
            c.listener.dock(state);
        }
    });
}

/// Вікно з віджетами. Його створює інтерфейс, а порядок вікон відстежує цей потік.
pub static WIDGETS: AtomicIsize = AtomicIsize::new(0);

/// Win+D піднімає сам стіл над звичайними вікнами, зокрема й над віджетами. Тоді ставимо їх одразу над ним,
/// а коли програми повертаються, опускаємо під них.
fn keep_above_desktop() {
    let widgets = HWND(WIDGETS.load(Ordering::Relaxed) as *mut _);
    let topmost = |h| unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
    // Під час редагування віджети стоять над усім.
    if !unsafe { IsWindow(Some(widgets)) }.as_bool() || topmost(widgets) {
        return;
    }
    let Ok(desktop) = (unsafe { FindWindowW(w!("Progman"), None) }) else { return };
    let above = |h| unsafe { GetWindow(h, GW_HWNDPREV) }.ok();
    let mut next = above(desktop);
    let mut covers_app = false;
    while let Some(h) = next.filter(|&h| h != widgets) {
        covers_app |= is_app_window(h);
        next = above(h);
    }
    let after = match next {
        None => above(desktop).filter(|&h| !topmost(h)).unwrap_or(HWND_TOP),
        Some(_) if covers_app => HWND_BOTTOM,
        Some(_) => return,
    };
    // Без WM_WINDOWPOSCHANGING: там вікно з віджетами завжди опускає себе донизу.
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING | SWP_ASYNCWINDOWPOS;
    unsafe {
        let _ = SetWindowPos(widgets, Some(after), 0, 0, 0, 0, flags);
    }
}

// ---------- потік ----------

fn run(listener: Box<dyn Listener>, ready: mpsc::Sender<Result<isize>>) {
    let main = match create_main() {
        Ok(h) => h,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    CONTEXT.set(Some(Context { main, listener, reserves: Vec::new(), enabled: false, attempts: 0, explorer: explorer_taskbar(), dock: None }));
    let hooks = [
        (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
        (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
        (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
        (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
        (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
    ]
    .map(|(from, to)| unsafe { SetWinEventHook(from, to, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT) });
    let _ = ready.send(Ok(main.0 as isize));
    rebuild();

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
        for h in hooks {
            let _ = UnhookWinEvent(h);
        }
    }
    release(with(|c| std::mem::take(&mut c.reserves)).unwrap_or_default());
}

fn create_main() -> Result<HWND> {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance.into(), lpszClassName: CLASS, ..Default::default() });
        // Звичайне приховане вікно: message-only не отримало б TaskbarCreated і WM_DISPLAYCHANGE.
        CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("Sill"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)
    }
}

extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    unsafe {
        if object != OBJID_WINDOW.0 || child != 0 || GetAncestor(hwnd, GA_ROOT) != hwnd && IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        thread_local!(static PENDING: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) });
        // Під час перетягування подій сотні на секунду. Не переставляємо таймер, інакше він не спрацює до кінця руху.
        if PENDING.get().is_none_or(|t| t.elapsed().as_millis() >= 50) {
            PENDING.set(Some(std::time::Instant::now()));
            with(|c| SetTimer(Some(c.main), TIMER_OCCUPANCY, 60, None));
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    static CREATED: OnceLock<u32> = OnceLock::new();
    let created = *CREATED.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    let is_main = with(|c| c.main == hwnd).unwrap_or(false);
    unsafe {
        match msg {
            WM_APPBAR => {
                if wp.0 as u32 == ABN_POSCHANGED
                    && let Some(Some(m)) = with(|c| c.reserves.iter().find(|r| r.hwnd == hwnd).map(|r| r.monitor))
                {
                    place(hwnd, m);
                }
                return LRESULT(0);
            }
            WM_CONFIGURE if is_main => {
                configure(wp.0 != 0);
                return LRESULT(0);
            }
            WM_DISPLAYCHANGE if is_main => {
                SetTimer(Some(hwnd), TIMER_OCCUPANCY, 1, None);
                SetTimer(Some(hwnd), TIMER_REBUILD, 500, None);
            }
            WM_TIMER if is_main => {
                if wp.0 != TIMER_VERIFY {
                    let _ = KillTimer(Some(hwnd), wp.0);
                }
                match wp.0 {
                    TIMER_OCCUPANCY => {
                        update_occupancy();
                        // Поки новий Explorer ініціалізується, його панель не чіпаємо.
                        if with(|c| c.enabled) == Some(true) && !starting() {
                            recovery::keep_taskbar_hidden();
                            // Після входу в Windows список іконок з'являється пізніше за нас, а Explorer може показати його знову.
                            if let Err(e) = recovery::hide_icons() {
                                log(format!("desktop icons were not hidden: {e}"));
                            }
                        }
                    }
                    TIMER_REBUILD => rebuild(),
                    TIMER_VERIFY => verify(),
                    TIMER_EXPLORER => {
                        EXPLORER_STARTING.set(false);
                        if with(|c| c.enabled) == Some(true) {
                            hide_native();
                        }
                        rebuild();
                    }
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_CLOSE if is_main => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            m if m == created && is_main => {
                // Те саме повідомлення розсилає наш трей, коли збирає іконки.
                let now = explorer_taskbar();
                if with(|c| std::mem::replace(&mut c.explorer, now)) == Some(now) {
                    return LRESULT(0);
                }
                log("explorer restarted");
                EXPLORER_STARTING.set(true);
                SetTimer(Some(hwnd), TIMER_EXPLORER, 4000, None);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

thread_local!(static EXPLORER_STARTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

fn starting() -> bool {
    EXPLORER_STARTING.get()
}

/// Рідні панель завдань та іконки столу.
fn hide_native() {
    if let Err(e) = recovery::hide_taskbar().and_then(|()| recovery::hide_icons()) {
        log(format!("taskbar or desktop icons were not hidden: {e}"));
    }
}

fn configure(enabled: bool) {
    if with(|c| std::mem::replace(&mut c.enabled, enabled)).is_none_or(|was| was == enabled) {
        return;
    }
    if enabled {
        if let Err(e) = recovery::remember_work_areas() {
            // Без журналу повернути все назад не можна, тому краще нічого не змінювати.
            log(format!("recovery journal was not written, changing nothing: {e}"));
            with(|c| c.enabled = false);
            return;
        }
        hide_native();
    } else {
        recovery::show_taskbar();
        recovery::show_icons();
    }
    rebuild();
}
