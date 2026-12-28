//! Прототип 3: смуга 44 px як AppBar на кожному моніторі та тимчасова права панель під дашборд.
//!
//! `run [seconds]` показує смуги, `panel` перемикає праву панель, `test` перевіряє все автоматично.

mod scale;

use std::{cell::RefCell, collections::BTreeMap, env, sync::OnceLock, time::{Duration, Instant}};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

const BAR_DIP: i32 = 44;
const PANEL_DIP: i32 = 412;
const WM_APPBAR: u32 = WM_APP + 1;
const WM_TOGGLE_PANEL: u32 = WM_APP + 2;
const TIMER_VERIFY: usize = 2;
const CLASS: PCWSTR = w!("SillSpikeAppBar");

struct Bar {
    hwnd: HWND,
    monitor: HMONITOR,
    edge: u32,
}

thread_local!(static SENT: RefCell<BTreeMap<u32, u32>> = const { RefCell::new(BTreeMap::new()) });
thread_local!(static BARS: RefCell<Vec<Bar>> = const { RefCell::new(Vec::new()) });

fn main() -> Result<()> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("run") => run(args.get(1).and_then(|s| s.parse().ok())),
        Some("panel") => {
            toggle_panel();
            Ok(())
        }
        Some("test") => test(),
        Some("fullscreen") => test_fullscreen(),
        Some("monitors") => test_monitors(),
        Some("scales") => test_scales(),
        Some("restore") => {
            restore_work_areas();
            Ok(())
        }
        Some("status") => {
            print_status();
            Ok(())
        }
        _ => {
            eprintln!("spike-appbar run [seconds] | panel | test | fullscreen | monitors | scales | restore | status");
            Ok(())
        }
    }
}

fn monitors() -> Vec<HMONITOR> {
    extern "system" fn push(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        unsafe { (*(out.0 as *mut Vec<HMONITOR>)).push(m) };
        TRUE
    }
    let mut out = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(push), LPARAM(&raw mut out as isize));
    }
    out
}

fn monitor_info(m: HMONITOR) -> MONITORINFO {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(m, &mut mi);
    }
    mi
}

fn dpi(m: HMONITOR) -> i32 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x as i32
}

fn px(dip: i32, m: HMONITOR) -> i32 {
    (dip * dpi(m) + 48) / 96
}

// ---------- відновлення робочої області ----------

fn journal() -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA")).join("SillSpike");
    std::fs::create_dir_all(&dir).expect("journal dir");
    dir.join("work-areas.txt")
}

fn save_work_areas() {
    // Журнал від попереднього збою містить справжній початковий стан.
    if !journal().exists() {
        let lines: Vec<String> = monitors().into_iter().map(monitor_info).map(|i| format!("{}={}", show(i.rcMonitor), show(i.rcWork))).collect();
        std::fs::write(journal(), lines.join("\n")).expect("journal");
    }
}

/// Новий Explorer успадковує робочу область другого монітора разом із нашою смугою,
/// але саму смугу не знає, тому ABM_REMOVE місце не звільняє.
fn restore_work_areas() {
    let Ok(saved) = std::fs::read_to_string(journal()) else { return };
    for i in monitors().into_iter().map(monitor_info) {
        let Some(work) = saved.lines().find_map(|l| l.strip_prefix(&format!("{}=", show(i.rcMonitor)))) else { continue };
        let n: Vec<i32> = work.split(',').filter_map(|v| v.parse().ok()).collect();
        if show(i.rcWork) == work || n.len() != 4 {
            continue;
        }
        println!("work area {} -> {work}", show(i.rcWork));
        let mut r = RECT { left: n[0], top: n[1], right: n[2], bottom: n[3] };
        unsafe {
            let _ = SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&raw mut r as *mut _), SPIF_SENDCHANGE);
        }
    }
    let _ = std::fs::remove_file(journal());
}

// ---------- смуга ----------

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() }
}

fn send(message: u32, d: &mut APPBARDATA) -> usize {
    SENT.with_borrow_mut(|s| *s.entry(message).or_default() += 1);
    unsafe { SHAppBarMessage(message, d) }
}

fn register(hwnd: HWND) {
    let mut d = data(hwnd);
    d.uCallbackMessage = WM_APPBAR;
    send(ABM_NEW, &mut d);
}

fn place(hwnd: HWND, monitor: HMONITOR, edge: u32) {
    let full = monitor_info(monitor).rcMonitor;
    let mut d = data(hwnd);
    d.uEdge = edge;
    d.rc = full;
    let size = |d: &mut APPBARDATA| {
        if edge == ABE_TOP {
            d.rc.bottom = d.rc.top + px(BAR_DIP, monitor);
        } else {
            d.rc.left = d.rc.right - px(PANEL_DIP, monitor);
        }
    };
    size(&mut d);
    unsafe {
        let asked = d.rc;
        send(ABM_QUERYPOS, &mut d);
        let answered = d.rc;
        size(&mut d);
        // Кожен ABM_SETPOS розсилає ABN_POSCHANGED іншим смугам, тому без цієї перевірки
        // дві смуги безкінечно переставляють одна одну.
        let mut now = RECT::default();
        let _ = GetWindowRect(hwnd, &mut now);
        if now == d.rc {
            return;
        }
        let want = d.rc;
        send(ABM_SETPOS, &mut d);
        if env::var_os("SPIKE_TRACE").is_some() {
            println!("asked={} answered={} want={} set={} work_after={}", show(asked), show(answered), show(want), show(d.rc), show(monitor_info(monitor).rcWork));
        }
        let r = d.rc;
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE);
    }
}

fn add_bar(monitor: HMONITOR, edge: u32) -> Result<()> {
    let at = monitor_info(monitor).rcMonitor;
    unsafe {
        // Explorer визначає монітор смуги за поточним положенням вікна, а не за rc з ABM_SETPOS.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, CLASS, w!("Sill bar"), WS_POPUP,
            at.left, at.top, 1, 1, None, None, Some(GetModuleHandleW(None)?.into()), None,
        )?;
        register(hwnd);
        BARS.with_borrow_mut(|b| b.push(Bar { hwnd, monitor, edge }));
        place(hwnd, monitor, edge);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    Ok(())
}

fn remove_bar(hwnd: HWND) {
    BARS.with_borrow_mut(|b| b.retain(|x| x.hwnd != hwnd));
    unsafe {
        send(ABM_REMOVE, &mut data(hwnd));
        let _ = DestroyWindow(hwnd);
    }
}

fn bars() -> Vec<(HWND, HMONITOR, u32)> {
    BARS.with_borrow(|b| b.iter().map(|x| (x.hwnd, x.monitor, x.edge)).collect())
}

fn reserved() -> bool {
    monitors().into_iter().all(|m| {
        let i = monitor_info(m);
        i.rcWork.top >= i.rcMonitor.top + px(BAR_DIP, m)
    })
}

fn rebuild() {
    for (h, _, _) in bars() {
        remove_bar(h);
    }
    for m in monitors() {
        let _ = add_bar(m, ABE_TOP);
    }
}

fn run(seconds: Option<u32>) -> Result<()> {
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: CLASS,
            hbrBackground: CreateSolidBrush(COLORREF(0x2F6347)),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        // Прихований координатор: переживає перебудову смуг і ловить broadcast-повідомлення.
        let main = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("Sill coordinator"), WS_POPUP, 0, 0, 0, 0, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
        save_work_areas();
        rebuild();
        if let Some(s) = seconds {
            SetTimer(Some(main), 1, s * 1000, None);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
    SENT.with_borrow(|s| println!("sent by message id: {s:?}"));
    for (h, _, _) in bars() {
        remove_bar(h);
    }
    // Explorer перераховує робочу область асинхронно.
    std::thread::sleep(Duration::from_millis(400));
    restore_work_areas();
    Ok(())
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    static CREATED: OnceLock<u32> = OnceLock::new();
    let created = *CREATED.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    let me = bars().into_iter().find(|b| b.0 == hwnd);
    unsafe {
        match (msg, me) {
            (WM_APPBAR, Some((_, m, edge))) => {
                match wp.0 as u32 {
                    ABN_POSCHANGED => place(hwnd, m, edge),
                    ABN_FULLSCREENAPP => {
                        println!("fullscreen={}", lp.0 != 0);
                        let _ = ShowWindow(hwnd, if lp.0 != 0 { SW_HIDE } else { SW_SHOWNOACTIVATE });
                    }
                    _ => {}
                }
                return LRESULT(0);
            }
            (WM_ACTIVATE, Some(_)) => {
                send(ABM_ACTIVATE, &mut data(hwnd));
            }
            (WM_WINDOWPOSCHANGED, Some(_)) => {
                send(ABM_WINDOWPOSCHANGED, &mut data(hwnd));
            }
            (WM_DPICHANGED, Some((_, m, edge))) => {
                place(hwnd, m, edge);
                return LRESULT(0);
            }
            (WM_DISPLAYCHANGE, None) => {
                println!("display change");
                rebuild();
            }
            (WM_TOGGLE_PANEL, None) => match bars().into_iter().find(|b| b.2 == ABE_RIGHT) {
                Some((h, _, _)) => remove_bar(h),
                None => {
                    let _ = add_bar(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), ABE_RIGHT);
                }
            },
            // Новий Explorer може прийняти реєстрацію раніше, ніж створить панель другого монітора.
            (WM_TIMER, None) if wp.0 == TIMER_VERIFY => {
                if reserved() {
                    let _ = KillTimer(Some(hwnd), TIMER_VERIFY);
                    println!("work areas verified");
                } else {
                    println!("work area missing, registering again");
                    rebuild();
                }
            }
            (WM_TIMER | WM_CLOSE, None) => PostQuitMessage(0),
            (m, None) if m == created => {
                println!("TaskbarCreated: registering again");
                rebuild();
                SetTimer(Some(hwnd), TIMER_VERIFY, 1500, None);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

// ---------- перевірка ззовні ----------

fn find(title: PCWSTR) -> Option<HWND> {
    unsafe { FindWindowW(CLASS, title).ok() }
}

fn toggle_panel() {
    if let Some(h) = find(w!("Sill coordinator")) {
        unsafe { SendMessageW(h, WM_TOGGLE_PANEL, None, None) };
    }
}

fn primary() -> HMONITOR {
    unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) }
}

fn show(r: RECT) -> String {
    format!("{},{},{},{}", r.left, r.top, r.right, r.bottom)
}

fn bar_visible() -> bool {
    find(w!("Sill bar")).is_some_and(|h| unsafe { IsWindowVisible(h) }.as_bool())
}

fn print_status() {
    for m in monitors() {
        let i = monitor_info(m);
        println!("monitor={} work={} scale={}%", show(i.rcMonitor), show(i.rcWork), dpi(m) * 100 / 96);
    }
    println!("bar_visible={}", bar_visible());
}

fn pump(ms: u64) {
    let start = Instant::now();
    let mut msg = MSG::default();
    while start.elapsed() < Duration::from_millis(ms) {
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Видима частина вікна: `GetWindowRect` розгорнутого вікна включає рамку за межами екрана.
fn client(h: HWND) -> RECT {
    let mut r = RECT::default();
    let mut p = POINT::default();
    unsafe {
        let _ = GetClientRect(h, &mut r);
        let _ = ClientToScreen(h, &mut p);
    }
    RECT { left: p.x, top: p.y, right: p.x + r.right, bottom: p.y + r.bottom }
}

fn check(name: &str, ok: bool, detail: String) {
    println!("{} {name}: {detail}", if ok { "PASS" } else { "FAIL" });
}

fn test_window() -> Result<HWND> {
    extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    unsafe {
        let class = w!("SillSpikeTestWindow");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: class,
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            ..Default::default()
        });
        CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("Sill test window"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 200, 200, 1200, 800, None, None, Some(GetModuleHandleW(None)?.into()), None)
    }
}

/// Windows віддає фокус лише процесу, який щойно отримував ввід, тому спершу тиснемо Alt.
fn take_focus(h: HWND) -> bool {
    unsafe {
        keybd_event(VK_MENU.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
        let _ = SetForegroundWindow(h);
        keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        pump(150);
        GetForegroundWindow() == h
    }
}

fn test_fullscreen() -> Result<()> {
    let full = monitor_info(primary()).rcMonitor;
    for round in 1..=3 {
        let h = test_window()?;
        pump(200);
        unsafe {
            SetWindowLongPtrW(h, GWL_STYLE, (WS_POPUP | WS_VISIBLE).0 as isize);
            SetWindowPos(h, Some(HWND_TOP), full.left, full.top, full.right - full.left, full.bottom - full.top, SWP_FRAMECHANGED)?;
        }
        let focused = take_focus(h);
        let start = Instant::now();
        while bar_visible() && start.elapsed() < Duration::from_secs(3) {
            pump(20);
        }
        let hidden = !bar_visible();
        let hide_ms = start.elapsed().as_millis();
        unsafe { DestroyWindow(h)? };
        let start = Instant::now();
        while !bar_visible() && start.elapsed() < Duration::from_secs(3) {
            pump(20);
        }
        check(&format!("fullscreen round {round}"), hidden && bar_visible(), format!("focused={focused} hidden={hidden} after {hide_ms}ms, back={} after {}ms", bar_visible(), start.elapsed().as_millis()));
        pump(200);
    }
    Ok(())
}

fn bars_visible() -> Vec<(HMONITOR, bool)> {
    let mut out = Vec::new();
    let mut prev = None;
    while let Ok(h) = unsafe { FindWindowExW(None, prev, CLASS, w!("Sill bar")) } {
        out.push(unsafe { (MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), IsWindowVisible(h).as_bool()) });
        prev = Some(h);
    }
    out
}

/// Повний екран на одному моніторі має ховати смугу лише там.
fn test_monitors() -> Result<()> {
    for m in monitors() {
        let r = monitor_info(m).rcMonitor;
        let h = test_window()?;
        unsafe {
            SetWindowLongPtrW(h, GWL_STYLE, (WS_POPUP | WS_VISIBLE).0 as isize);
            SetWindowPos(h, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED)?;
        }
        let focused = take_focus(h);
        pump(900);
        let state = bars_visible();
        let ok = state.iter().all(|(bar, visible)| (*bar == m) != *visible);
        let text: Vec<String> = state.iter().map(|(bar, v)| format!("{}: visible={v}", show(monitor_info(*bar).rcMonitor))).collect();
        check(&format!("fullscreen on {}", show(r)), ok, format!("focused={focused} | {}", text.join(" | ")));
        unsafe { DestroyWindow(h)? };
        pump(700);
        check("  all bars back", bars_visible().iter().all(|b| b.1), String::new());
    }
    Ok(())
}

fn test() -> Result<()> {
    let m = primary();
    let full = monitor_info(m).rcMonitor;
    let bar = px(BAR_DIP, m);
    check("work area", monitor_info(m).rcWork.top == full.top + bar, show(monitor_info(m).rcWork));
    let h = test_window()?;
    pump(300);
    let normal = client(h);
    unsafe {
        let _ = SetForegroundWindow(h);
        let _ = ShowWindow(h, SW_MAXIMIZE);
    }
    pump(600);
    let max = client(h);
    check("maximized starts under bar", max.top >= full.top + bar && max.right == full.right, show(max));

    toggle_panel();
    pump(900);
    let side = client(h);
    let zoomed = unsafe { IsZoomed(h) }.as_bool();
    check("dashboard panel narrows window", side.right == full.right - px(PANEL_DIP, m) && zoomed, format!("{} still_maximized={zoomed}", show(side)));
    toggle_panel();
    pump(900);
    check("window returns after panel", client(h) == max, show(client(h)));

    unsafe {
        let style = GetWindowLongPtrW(h, GWL_STYLE);
        let _ = ShowWindow(h, SW_RESTORE);
        SetWindowLongPtrW(h, GWL_STYLE, (WS_POPUP | WS_VISIBLE).0 as isize);
        SetWindowPos(h, Some(HWND_TOP), full.left, full.top, full.right - full.left, full.bottom - full.top, SWP_FRAMECHANGED)?;
        let _ = SetForegroundWindow(h);
        pump(1200);
        let foreground = GetForegroundWindow() == h;
        check("bar hides for borderless fullscreen", !bar_visible(), format!("bar_visible={} test_window_foreground={foreground}", bar_visible()));
        SetWindowLongPtrW(h, GWL_STYLE, style);
        SetWindowPos(h, None, 200, 200, 1200, 800, SWP_FRAMECHANGED | SWP_NOZORDER)?;
        pump(1200);
        check("bar returns after fullscreen", bar_visible(), format!("bar_visible={}", bar_visible()));
        check("normal window size returns", client(h) == normal, show(client(h)));
        DestroyWindow(h)?;
    }
    Ok(())
}

/// Проходить масштаби 100–200% на основному моніторі й завжди повертає початковий.
fn test_scales() -> Result<()> {
    let screen = scale::Screen::primary()?;
    let original = screen.current()?;
    println!("original={original}% available={:?}", screen.available()?);
    let h = test_window()?;
    unsafe {
        let _ = ShowWindow(h, SW_MAXIMIZE);
    }
    for s in screen.available()?.into_iter().filter(|s| (100..=200).contains(s)) {
        if let Err(e) = screen.set(s) {
            println!("FAIL set {s}%: {e}");
            continue;
        }
        pump(1300);
        let m = primary();
        let i = monitor_info(m);
        let want = i.rcMonitor.top + px(BAR_DIP, m);
        let c = client(h);
        let mut b = RECT::default();
        if let Some(bar) = find(w!("Sill bar")) {
            unsafe { GetWindowRect(bar, &mut b)? };
        }
        check(
            &format!("scale {s}%"),
            dpi(m) * 100 / 96 == s && i.rcWork.top == want && c.top >= want && b.bottom == want && b.right == i.rcMonitor.right,
            format!("dpi={}% bar={} work={} window={}", dpi(m) * 100 / 96, show(b), show(i.rcWork), show(c)),
        );
    }
    screen.set(original)?;
    pump(1500);
    println!("restored={}%", screen.current()?);
    unsafe { DestroyWindow(h) }
}
