use crate::{
    autostart,
    badges::Badges,
    bars::{BarPlace, BarState, Bars, Listener, WIDGETS},
    glass::{self, Pane},
    desktop::{self, Item},
    developer,
    guard, icons, keyboard,
    launcher::{self, Catalog, Page, Power},
    linux,
    media::{self, Media},
    mixer::{self, Channel, Player},
    occupancy::DockState,
    processes,
    quick::{self, Load, Quick, Toggle},
    settings::{self, Group, Settings},
    system::{self, System},
    tasks::{self, App},
    thumbnails::{self, Slot},
    tray::{self, Press, Tray, TrayItem},
    update,
    util::log,
    wallpaper::{self, Control, Library, Wallpaper},
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicIsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, RunEvent, State, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::Threading::*,
    UI::{
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

/// Перше є типовим для Tauri, а власні аргументи його замінюють. Без відеокарти великі прозорі вікна займають 235 МБ замість 430-630.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-gpu";
/// Висота вікна смуги в CSS-пікселях: на основному моніторі блоки з тінню, на інших ще й картки вікон.
const BAR_WINDOW: f64 = 72.0;
const BAR_WINDOW_WITH_CARDS: f64 = 520.0;
/// Док із місцем для карток вікон над ним.
const DOCK_WINDOW: f64 = 520.0;
/// «Пуск» разом із полями для тіні та відстань від нижнього краю екрана.
const START_WINDOW: (f64, f64) = (784.0, 608.0);
const START_BOTTOM: f64 = 48.0;
/// Острів і дашборд із місцем для тіні, згори монітора. Острів має вікно на всю ширину: від трея він відсувається ліворуч.
const ISLAND_WINDOW: f64 = 280.0;
const DASHBOARD_WINDOW: (f64, f64) = (420.0, 800.0);

struct Shell {
    path: PathBuf,
    settings: Mutex<Settings>,
    states: Mutex<Vec<BarState>>,
    places: Mutex<Vec<BarPlace>>,
    bars: Mutex<Option<Bars>>,
    tray: Mutex<Option<Tray>>,
    apps: Mutex<Vec<App>>,
    tray_items: Mutex<Vec<TrayItem>>,
    badges: Mutex<Badges>,
    system: Mutex<System>,
    primary: Mutex<Option<BarPlace>>,
    dock: Mutex<DockState>,
    catalog: Mutex<Catalog>,
    media: Mutex<Option<Media>>,
    desktop_items: Mutex<Vec<Item>>,
    /// Коли «Пуск» і дашборд востаннє сховалися.
    hidden: Mutex<HashMap<String, Instant>>,
    /// Вікно, з якого клавіатурою перейшли в смугу.
    before_bar: Mutex<Option<isize>>,
    /// Вікна смуг перебудовує лише один потік одночасно.
    building: Mutex<()>,
}

struct Notify(AppHandle);

impl Listener for Notify {
    fn places(&self, places: Vec<BarPlace>) {
        let shell = self.0.state::<Shell>();
        *shell.states.lock().unwrap() = places.iter().map(|p| BarState { primary: p.primary, ..Default::default() }).collect();
        shell.places.lock().unwrap().clone_from(&places);
        let app = self.0.clone();
        // Створення вікна чекає на головний потік, тому потік смуг ним не блокуємо.
        thread::spawn(move || sync_bars(&app, &places));
    }

    fn primary(&self, place: BarPlace) {
        *self.0.state::<Shell>().primary.lock().unwrap() = Some(place);
        let app = self.0.clone();
        thread::spawn(move || sync_overlays(&app));
    }

    fn dock(&self, state: DockState) {
        *self.0.state::<Shell>().dock.lock().unwrap() = state;
        if let Some(w) = self.0.get_webview_window("dock") {
            show_bar(&w, !state.fullscreen);
        }
        if let Some(w) = self.0.get_webview_window("island") {
            show_bar(&w, !state.fullscreen);
        }
        if state.fullscreen {
            // Вікно ховає головний потік, а потік смуг на нього не чекає.
            let app = self.0.clone();
            thread::spawn(move || hide_flyout(&app, "dashboard"));
        }
        let _ = self.0.emit("dock-state", state);
    }

    fn state(&self, index: usize, state: BarState) {
        if let Some(s) = self.0.state::<Shell>().states.lock().unwrap().get_mut(index) {
            *s = state;
        }
        let label = format!("bar-{index}");
        if let Some(w) = self.0.get_webview_window(&label) {
            show_bar(&w, !state.fullscreen);
            let _ = self.0.emit_to(&label, "bar-state", state);
        }
    }
}

fn hwnd(w: &WebviewWindow) -> Option<HWND> {
    w.hwnd().ok().map(|h| HWND(h.0))
}

fn show_bar(w: &WebviewWindow, visible: bool) {
    if let Some(h) = hwnd(w) {
        unsafe {
            let _ = ShowWindowAsync(h, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
}

/// Вікна, показані через `show_bar`, tao вважає прихованими, і його `set_focus` на них не діє.
fn focus_overlay(w: &WebviewWindow) {
    tasks::take_foreground_right();
    if let Some(h) = hwnd(w) {
        let _ = unsafe { SetForegroundWindow(h) };
    }
}

/// Вікно без рамки поверх інших. Наявне повертає як є.
fn overlay(app: &AppHandle, label: &str, focusable: bool) -> Option<WebviewWindow> {
    if let Some(w) = app.get_webview_window(label) {
        return Some(w);
    }
    let built = WebviewWindowBuilder::new(app, label, WebviewUrl::default())
        .additional_browser_args(BROWSER_ARGS)
        .no_redirection_bitmap(true)
        .title("Sill")
        .decorations(false)
        .shadow(false)
        .transparent(true)
        .resizable(false)
        .always_on_top(label != "desktop")
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build();
    let window = built.inspect_err(|e| log(format!("{label} was not created: {e}"))).ok()?;
    let h = hwnd(&window)?;
    // Доки React не повідомить форму, вікно не має перехоплювати кліки.
    glass::clip_window(h, &[], 1.0);
    unsafe {
        // Вікно на весь екран Windows інакше сприймає за гру й просить смугу сховатися.
        let _ = SetPropW(h, windows::core::w!("NonRudeHWND"), Some(windows::Win32::Foundation::HANDLE(std::ptr::dangling_mut())));
        let extra = if focusable { WS_EX_TOOLWINDOW } else { WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE };
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex & !(WS_EX_APPWINDOW.0 as isize) | extra.0 as isize);
    }
    let level = match label {
        "desktop" => Level::Desktop,
        l if l.starts_with("bar-") => Level::Bar,
        _ => Level::Top,
    };
    if label == "island" {
        ISLAND.store(h.0 as isize, Ordering::Relaxed);
    }
    if level == Level::Desktop {
        WIDGETS.store(h.0 as isize, Ordering::Relaxed);
    }
    let w = window.clone();
    // Підміняти обробник вікна можна лише з його потоку.
    let _ = window.run_on_main_thread(move || {
        let Some(h) = hwnd(&w) else { return };
        unsafe {
            if !SetWindowSubclass(h, Some(without_frame), 1, level as usize).as_bool() {
                log("window frame was not removed");
            }
            SetWindowLongPtrW(h, GWL_STYLE, GetWindowLongPtrW(h, GWL_STYLE));
            let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            if level != Level::Top {
                let _ = SetWindowPos(h, Some(if level == Level::Bar { HWND_TOPMOST } else { HWND_BOTTOM }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    });
    Some(window)
}

/// Де вікно тримається серед інших.
#[derive(Clone, Copy, PartialEq)]
enum Level {
    Top,
    /// Під островом, але над програмами.
    Bar,
    /// Над шпалерами, під усіма програмами. Під час редагування столу над усім.
    Desktop,
}

static EDITING: AtomicBool = AtomicBool::new(false);

/// Острів стоїть над суцільною смугою, хоч яке з двох вікон з'явилося чи отримало клік останнім.
static ISLAND: AtomicIsize = AtomicIsize::new(0);

/// Обрізаному вікну Windows малює під блоками заголовок у старому стилі: навіть без `WS_CAPTION`, коли змінюється активність.
/// tao до того ж повертає стилі рамки, тож прибираємо їх під час кожної зміни.
extern "system" fn without_frame(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, level: usize) -> LRESULT {
    /// Недокументовані повідомлення, якими теми малюють заголовок і рамку.
    const WM_NCUAHDRAWCAPTION: u32 = 0xAE;
    const WM_NCUAHDRAWFRAME: u32 = 0xAF;
    unsafe {
        match msg {
            WM_NCPAINT | WM_NCUAHDRAWCAPTION | WM_NCUAHDRAWFRAME => LRESULT(0),
            // -1: змінити активність, але нічого не перемальовувати.
            WM_NCACTIVATE => DefSubclassProc(h, msg, wp, LPARAM(-1)),
            WM_WINDOWPOSCHANGING if level == Level::Bar as usize => {
                let island = HWND(ISLAND.load(Ordering::Relaxed) as *mut _);
                let position = &mut *(lp.0 as *mut WINDOWPOS);
                if !position.flags.contains(SWP_NOZORDER) && IsWindow(Some(island)).as_bool() {
                    position.hwndInsertAfter = island;
                }
                DefSubclassProc(h, msg, wp, lp)
            }
            WM_WINDOWPOSCHANGING if level == Level::Desktop as usize => {
                let position = &mut *(lp.0 as *mut WINDOWPOS);
                if !position.flags.contains(SWP_NOZORDER) {
                    position.hwndInsertAfter = if EDITING.load(Ordering::Relaxed) { HWND_TOPMOST } else { HWND_BOTTOM };
                }
                DefSubclassProc(h, msg, wp, lp)
            }
            WM_STYLECHANGING if wp.0 as i32 == GWL_STYLE.0 => {
                let result = DefSubclassProc(h, msg, wp, lp);
                (*(lp.0 as *mut STYLESTRUCT)).styleNew &= !(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX).0;
                result
            }
            _ => DefSubclassProc(h, msg, wp, lp),
        }
    }
}

/// Острів, дашборд, док і «Пуск» на основному моніторі. Вимкнений модуль не має вікна.
fn sync_overlays(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let _one = shell.building.lock().unwrap();
    let settings = shell.settings.lock().unwrap().clone();
    let Some(place) = *shell.primary.lock().unwrap() else { return };
    let (m, scale) = (place.monitor, place.scale);
    let px = |css: f64| (css * scale).round() as i32;
    let put = |w: &WebviewWindow, r: (i32, i32, i32, i32)| {
        let _ = w.set_position(PhysicalPosition::new(r.0, r.1));
        let _ = w.set_size(PhysicalSize::new(r.2 as u32, r.3 as u32));
    };
    for label in ["desktop", "island", "dashboard", "dock", "start"] {
        if !(settings.panels || label == "desktop" && settings.widgets) {
            hide_flyout(app, label);
            if let Some(w) = app.get_webview_window(label) {
                let _ = w.destroy();
            }
            continue;
        }
        let Some(w) = overlay(app, label, matches!(label, "start" | "dashboard")) else { continue };
        match label {
            "dock" => put(&w, (m.left, m.bottom - px(DOCK_WINDOW), m.right - m.left, px(DOCK_WINDOW))),
            "desktop" => put(&w, (m.left, m.top, m.right - m.left, m.bottom - m.top)),
            "island" => put(&w, (m.left, m.top, m.right - m.left, px(ISLAND_WINDOW))),
            "dashboard" => put(&w, (m.right - px(DASHBOARD_WINDOW.0), m.top, px(DASHBOARD_WINDOW.0), px(DASHBOARD_WINDOW.1).min(m.bottom - m.top))),
            _ => {
                let height = px(START_WINDOW.1).min(m.bottom - m.top - px(START_BOTTOM));
                put(&w, ((m.left + m.right - px(START_WINDOW.0)) / 2, m.bottom - px(START_BOTTOM) - height, px(START_WINDOW.0), height));
            }
        }
        if label == "desktop" {
            show_bar(&w, true);
        } else if matches!(label, "dock" | "island") {
            show_bar(&w, !shell.dock.lock().unwrap().fullscreen);
        }
    }
}

/// «Пуск» і дашборд: вікна, що відкриваються кнопкою.
/// Довше за згасання меню в Start.css і коротше за REOPEN.
const FADE: Duration = Duration::from_millis(180);
const REOPEN: Duration = Duration::from_millis(250);

fn just_hidden(app: &AppHandle, label: &str) -> bool {
    app.state::<Shell>().hidden.lock().unwrap().get(label).is_some_and(|t| t.elapsed() < REOPEN)
}

fn hide_flyout(app: &AppHandle, label: &str) {
    let Some(w) = app.get_webview_window(label) else { return };
    if !w.is_visible().unwrap_or(false) || matches!(label, "dock" | "island" | "desktop") {
        return;
    }
    if just_hidden(app, label) {
        return;
    }
    app.state::<Shell>().hidden.lock().unwrap().insert(label.into(), Instant::now());
    let _ = app.emit(&format!("{label}-open"), false);
    if label != "start" {
        let _ = w.hide();
        return;
    }
    // Меню має згаснути до того, як вікно зникне: наступний показ починається з останнього кадру.
    thread::spawn(move || {
        thread::sleep(FADE);
        let _ = w.hide();
    });
}

fn toggle_flyout(app: &AppHandle, label: &str) {
    let Some(w) = app.get_webview_window(label) else { return };
    // Клік по кнопці спершу забирає фокус і ховає вікно: вдруге відкривати його не треба.
    if just_hidden(app, label) {
        return;
    }
    if w.is_visible().unwrap_or(false) {
        hide_flyout(app, label);
        return;
    }
    let _ = app.emit(&format!("{label}-open"), true);
    let _ = w.show();
    tasks::take_foreground_right();
    let _ = w.set_focus();
    if label == "start" {
        launcher::refresh();
    }
}

/// Фокус клавіатури в смузі основного монітора. Escape повертає попереднє вікно.
fn focus_bar(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let Some(index) = shell.places.lock().unwrap().iter().position(|p| p.primary) else { return };
    let label = format!("bar-{index}");
    let Some(w) = app.get_webview_window(&label) else { return };
    *shell.before_bar.lock().unwrap() = Some(unsafe { GetForegroundWindow() }.0 as isize);
    focus_overlay(&w);
    let _ = app.emit_to(&label, "bar-focus", ());
}

/// Перше заповнення дока і «Пуску» програмами з рідної панелі завдань.
fn import_pins(app: &AppHandle, catalog: &Catalog) {
    let shell = app.state::<Shell>();
    let mut settings = shell.settings.lock().unwrap();
    if settings.dock_pins.is_some() || catalog.apps.is_empty() {
        return;
    }
    let pins = launcher::taskbar_pins(&catalog.apps);
    let mut next = settings.clone();
    if next.start_groups.is_empty() && !pins.is_empty() {
        next.start_groups = vec![Group { name: "Pinned".into(), apps: pins.clone() }];
    }
    // Стільки вміщається в док (`MAX_DOCK` в інтерфейсі).
    next.dock_pins = Some(pins.into_iter().take(10).collect());
    if let Err(e) = settings::save(&shell.path, &next) {
        log(format!("pinned apps were not saved: {e}"));
    }
    *settings = next.clone();
    drop(settings);
    let _ = app.emit("settings", next);
}

fn sync_bars(app: &AppHandle, places: &[BarPlace]) {
    let shell = app.state::<Shell>();
    let _one = shell.building.lock().unwrap();
    for (label, w) in app.webview_windows() {
        if label.strip_prefix("bar-").and_then(|n| n.parse::<usize>().ok()).is_some_and(|n| n >= places.len()) {
            let _ = w.destroy();
        }
    }
    for (i, p) in places.iter().enumerate() {
        let label = format!("bar-{i}");
        let Some(window) = overlay(app, &label, false) else { continue };
        let height = if p.primary { BAR_WINDOW } else { BAR_WINDOW_WITH_CARDS };
        // Спершу положення: перехід на інший монітор змінює масштаб і розмір.
        let _ = window.set_position(PhysicalPosition::new(p.monitor.left, p.monitor.top));
        let _ = window.set_size(PhysicalSize::new((p.monitor.right - p.monitor.left) as u32, (height * p.scale) as u32));
        let state = shell.states.lock().unwrap().get(i).copied().unwrap_or_default();
        let _ = app.emit_to(&label, "bar-state", state);
        show_bar(&window, !state.fullscreen);
    }
    send_apps(app);
}

/// Кожна смуга отримує лише вікна свого монітора.
fn send_apps(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let apps = shell.apps.lock().unwrap().clone();
    let places = shell.places.lock().unwrap().clone();
    let _ = app.emit_to("dock", "all-apps", &apps);
    for (i, p) in places.iter().enumerate() {
        let _ = app.emit_to(format!("bar-{i}"), "apps", tasks::on_monitor(&apps, p.monitor));
    }
}

/// Звичайне вікно Sill. Існує лише доки відкрите, тож закрите не займає пам'яті.
fn open_window(app: &AppHandle, label: &'static str, url: String, title: &'static str, size: (f64, f64), min: (f64, f64)) {
    let app = app.clone();
    thread::spawn(move || {
        tasks::take_foreground_right();
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.unminimize();
            let _ = w.set_focus();
            return;
        }
        let built = WebviewWindowBuilder::new(&app, label, WebviewUrl::App(url.into()))
            .additional_browser_args(BROWSER_ARGS)
            .no_redirection_bitmap(true)
            .title(title)
            .inner_size(size.0, size.1)
            .min_inner_size(min.0, min.1)
            .center()
            .decorations(false)
            .shadow(false)
            .transparent(true)
            .build();
        if let Err(e) = built {
            log(format!("{label} window was not created: {e}"));
        }
    });
}

fn open_settings(app: &AppHandle) {
    open_window(app, "settings", "index.html".into(), "Sill", (1120.0, 720.0), (820.0, 560.0));
}

fn quit(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        app.state::<Shell>().tray.lock().unwrap().take();
        if let Some(mut bars) = app.state::<Shell>().bars.lock().unwrap().take() {
            bars.stop();
        }
        // Панель завдань і робочі області повертає сторож, щойно цей процес завершиться.
        app.exit(0);
    });
}

fn apply(app: &AppHandle, settings: &Settings) {
    thread::spawn({
        let app = app.clone();
        move || sync_overlays(&app)
    });
    let shell = app.state::<Shell>();
    let mut tray = shell.tray.lock().unwrap();
    if !settings.panels {
        *tray = None;
    } else if tray.is_none() {
        let (app, dock) = (app.clone(), app.clone());
        let started = Tray::start(
            move |items| {
                let _ = app.emit("tray", &items);
                *app.state::<Shell>().tray_items.lock().unwrap() = items;
            },
            move |badges| {
                let _ = dock.emit_to("dock", "badges", &badges);
                *dock.state::<Shell>().badges.lock().unwrap() = badges;
            },
        );
        *tray = started.inspect_err(|e| log(format!("tray did not start: {e}"))).ok();
    }
    if let Some(b) = shell.bars.lock().unwrap().as_ref() {
        b.configure(settings.panels);
    }
}

// ---------- команди ----------

#[tauri::command]
async fn get_settings(shell: State<'_, Shell>) -> Result<Settings, String> {
    Ok(shell.settings.lock().unwrap().clone())
}

#[tauri::command]
async fn set_settings(app: AppHandle, shell: State<'_, Shell>, settings: Settings) -> Result<(), String> {
    settings::save(&shell.path, &settings).map_err(|e| e.to_string())?;
    let before = std::mem::replace(&mut *shell.settings.lock().unwrap(), settings.clone());
    if settings.updates != before.updates {
        update::request(update::Request::Check);
    }
    apply(&app, &settings);
    app.emit("settings", settings).map_err(|e| e.to_string())
}

#[tauri::command]
async fn bar_state(window: WebviewWindow, shell: State<'_, Shell>) -> Result<BarState, String> {
    Ok(shell.states.lock().unwrap().get(bar_index(&window)?).copied().unwrap_or_default())
}

fn bar_index(window: &WebviewWindow) -> Result<usize, String> {
    window.label().strip_prefix("bar-").and_then(|n| n.parse().ok()).ok_or_else(|| "not a bar".into())
}

#[tauri::command]
async fn apps(window: WebviewWindow, shell: State<'_, Shell>) -> Result<Vec<App>, String> {
    let place = shell.places.lock().unwrap().get(bar_index(&window)?).copied();
    Ok(place.map_or_else(Vec::new, |p| tasks::on_monitor(&shell.apps.lock().unwrap(), p.monitor)))
}

#[tauri::command]
async fn tray_items(shell: State<'_, Shell>) -> Result<Vec<TrayItem>, String> {
    Ok(shell.tray_items.lock().unwrap().clone())
}

#[tauri::command]
async fn badges(shell: State<'_, Shell>) -> Result<Badges, String> {
    Ok(shell.badges.lock().unwrap().clone())
}

#[tauri::command]
async fn system_state(shell: State<'_, Shell>) -> Result<System, String> {
    Ok(shell.system.lock().unwrap().clone())
}

#[tauri::command]
async fn dock_state(shell: State<'_, Shell>) -> Result<DockState, String> {
    Ok(*shell.dock.lock().unwrap())
}

#[tauri::command]
async fn all_apps(shell: State<'_, Shell>) -> Result<Vec<App>, String> {
    Ok(shell.apps.lock().unwrap().clone())
}

#[tauri::command]
async fn catalog(shell: State<'_, Shell>) -> Result<Catalog, String> {
    Ok(shell.catalog.lock().unwrap().clone())
}

#[tauri::command]
async fn start_menu(app: AppHandle, open: bool) {
    if open { toggle_flyout(&app, "start") } else { hide_flyout(&app, "start") }
}

#[tauri::command]
async fn desktop_items(shell: State<'_, Shell>) -> Result<Vec<Item>, String> {
    Ok(shell.desktop_items.lock().unwrap().clone())
}

#[tauri::command]
async fn desktop_menu(ids: Vec<String>) {
    desktop::show_menu(ids);
}

#[tauri::command]
async fn delete_desktop_items(ids: Vec<String>) {
    desktop::delete(ids);
}

#[tauri::command]
async fn show_system_icons(show: bool) {
    desktop::show_system_icons(show);
}

#[tauri::command]
async fn focus_desktop(app: AppHandle) {
    if let Some(w) = app.get_webview_window("desktop") {
        focus_overlay(&w);
    }
}

/// Редагування столу: вікно з віджетами тимчасово стає над програмами.
#[tauri::command]
async fn edit_desktop(app: AppHandle, on: bool) {
    let Some(w) = app.get_webview_window("desktop") else { return };
    EDITING.store(on, Ordering::Relaxed);
    let _ = app.emit("desktop-edit", on);
    if let Some(h) = hwnd(&w) {
        unsafe {
            let _ = SetWindowPos(h, Some(if on { HWND_TOPMOST } else { HWND_BOTTOM }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
    if on {
        focus_overlay(&w);
    }
}

/// З чого починає монітор ресурсів.
#[derive(Clone, Copy, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
enum View {
    Cpu,
    Memory,
    Overview,
}

#[tauri::command]
async fn show_monitor(app: AppHandle, view: View) {
    let _ = app.emit_to("monitor", "monitor-view", view);
    let name = match view {
        View::Cpu => "cpu",
        View::Memory => "memory",
        View::Overview => "overview",
    };
    open_window(&app, "monitor", format!("index.html?view={name}"), "Resource monitor", (440.0, 780.0), (380.0, 420.0));
}

#[tauri::command]
async fn system_detail() -> Option<developer::Detail> {
    developer::detail()
}

#[tauri::command]
async fn developer_state() -> Option<developer::State> {
    developer::read()
}

#[tauri::command]
async fn wallpaper_stopped() -> Option<bool> {
    wallpaper::stopped()
}

#[tauri::command]
async fn stop_sessions() {
    log("stop all sessions requested");
    developer::stop_sessions();
}

#[tauri::command]
async fn shutdown_wsl() -> bool {
    log("WSL shutdown requested");
    linux::shutdown()
}

#[tauri::command]
async fn worktrees() -> Vec<developer::Worktree> {
    developer::worktrees()
}

#[tauri::command]
async fn processes(order: processes::Order) -> processes::Top {
    processes::top(order)
}

#[tauri::command]
async fn load() -> Load {
    quick::load()
}

#[tauri::command]
async fn dashboard(app: AppHandle, open: bool) {
    if open { toggle_flyout(&app, "dashboard") } else { hide_flyout(&app, "dashboard") }
}

#[tauri::command]
async fn media_state(shell: State<'_, Shell>) -> Result<Option<Media>, String> {
    Ok(shell.media.lock().unwrap().clone())
}

/// Програма, де грає музика, та її вікно, якщо воно є.
fn player(shell: &Shell) -> Option<(String, Option<i64>)> {
    let id = shell.media.lock().unwrap().as_ref().map(|m| m.app.clone())?;
    let file = format!("\\{}", id.to_lowercase());
    let window = shell.apps.lock().unwrap().iter().find(|a| a.id == id || a.id.to_lowercase().ends_with(&file)).map(|a| a.recent);
    Some((id, window))
}

/// Коли вікна немає, запускає програму: так вона повертається з трея.
#[tauri::command]
async fn open_player(shell: State<'_, Shell>) -> Result<(), String> {
    match player(&shell) {
        Some((_, Some(w))) => tasks::activate(w),
        Some((id, None)) => launcher::launch(&id),
        None => {}
    }
    Ok(())
}

fn sound_of(shell: &Shell) -> Option<Player> {
    player(shell).map(|(id, window)| Player { id, path: window.and_then(tasks::window_path) })
}

#[tauri::command]
async fn media_action(action: media::Action) {
    media::act(action);
}

#[tauri::command]
async fn player_volume(shell: State<'_, Shell>) -> Result<Option<Channel>, String> {
    Ok(sound_of(&shell).and_then(|p| mixer::read(&p)))
}

#[tauri::command]
async fn set_player_volume(shell: State<'_, Shell>, level: u8) -> Result<(), String> {
    sound_of(&shell).map_or(Ok(()), |p| mixer::set(&p, level)).map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_volume(level: u8) {
    system::set_volume(level);
}

pub fn updates_allowed(app: &AppHandle) -> bool {
    app.state::<Shell>().settings.lock().unwrap().updates
}

#[tauri::command]
async fn update_state(app: AppHandle) -> update::State {
    update::state(&app)
}

#[tauri::command]
async fn install_update() {
    update::request(update::Request::Install);
}

#[tauri::command]
async fn autostart_state() -> bool {
    autostart::is_on()
}

#[tauri::command]
async fn set_autostart(on: bool) -> Result<(), String> {
    autostart::set(on)
}

#[tauri::command]
async fn wallpapers() -> Library {
    wallpaper::library()
}

#[tauri::command]
async fn set_wallpaper(wallpaper: Wallpaper) -> Result<(), String> {
    wallpaper::set(&wallpaper).inspect_err(|e| log(format!("wallpaper was not set: {e}")))
}

#[tauri::command]
async fn wallpaper_colours(file: String) -> Vec<String> {
    wallpaper::colours(&file)
}

#[tauri::command]
async fn control_wallpaper(control: Control) -> Result<(), String> {
    wallpaper::control(control)
}

#[tauri::command]
async fn pick_picture(window: WebviewWindow) -> Option<String> {
    wallpaper::pick(hwnd(&window).map(|h| h.0 as isize))
}

#[tauri::command]
async fn quick_state() -> Quick {
    quick::read()
}

#[tauri::command]
async fn set_quick(toggle: Toggle, on: bool) -> Result<(), String> {
    quick::set(toggle, on).map_err(|e| {
        log(format!("{toggle:?} was not changed: {e}"));
        e.to_string()
    })
}

#[tauri::command]
async fn launch_app(id: String) {
    launcher::launch(&id);
}

#[tauri::command]
async fn open_file(path: String) {
    launcher::open_file(path);
}

#[tauri::command]
async fn open_windows_settings(page: Page) {
    launcher::open_settings(page);
}

#[tauri::command]
async fn power(action: Power) {
    launcher::power(action);
}

#[tauri::command]
async fn toggle_desktop() {
    tasks::toggle_desktop();
}

/// Основна смуга низька заради відеопам'яті, тому місце для панелі має лише доки та відкрита.
#[tauri::command]
async fn stretch_bar(window: WebviewWindow, on: bool) -> tauri::Result<()> {
    let height = if on { BAR_WINDOW_WITH_CARDS } else { BAR_WINDOW };
    window.set_size(PhysicalSize::new(window.inner_size()?.width, (height * window.scale_factor()?) as u32))
}

#[tauri::command]
async fn leave_bar(shell: State<'_, Shell>) -> Result<(), String> {
    if let Some(h) = shell.before_bar.lock().unwrap().take() {
        tasks::activate(h as i64);
    }
    Ok(())
}

#[tauri::command]
async fn activate_window(id: i64) {
    tasks::activate(id);
}

#[tauri::command]
async fn minimize_window(id: i64) {
    tasks::minimize(id);
}

#[tauri::command]
async fn close_window(id: i64) {
    tasks::close(id);
}

#[tauri::command]
async fn press_tray(id: String, press: Press) {
    tray::press(&id, press);
}

#[tauri::command]
async fn next_language() {
    system::next_language();
}

#[tauri::command]
async fn set_thumbnails(window: WebviewWindow, slots: Vec<Slot>) -> Result<(), String> {
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let w = window.clone();
    window
        .run_on_main_thread(move || {
            if let Some(h) = hwnd(&w) {
                thumbnails::set(h, &slots, scale);
            }
        })
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_panes(window: WebviewWindow, panes: Vec<Pane>, blur: bool) -> Result<(), String> {
    let scale = window.scale_factor().map_err(|e| e.to_string())? as f32;
    let clipped = !matches!(window.label(), "settings" | "monitor");
    let w = window.clone();
    window
        .run_on_main_thread(move || {
            let Some(h) = hwnd(&w) else { return };
            if let Err(e) = glass::set(h, if blur { &panes } else { &[] }, scale) {
                log(format!("glass: {e}"));
            }
            if clipped {
                glass::clip_window(h, &panes, scale);
            }
        })
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn show_settings(app: AppHandle) {
    open_settings(&app);
}

#[tauri::command]
async fn restore_windows(app: AppHandle) {
    log("restore requested");
    quit(&app);
}

// ---------- запуск ----------

pub fn run(guard_pid: u32, quiet: bool) {
    guard::keep_alive(guard_pid);
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_uri_scheme_protocol("icon", |_, request| {
            let png = icons::png(request.uri().path().trim_start_matches('/'));
            let response = tauri::http::Response::builder().status(if png.is_some() { 200 } else { 404 });
            // Назва є відбитком пікселів, тож вміст за адресою не змінюється.
            let response = response.header("Content-Type", "image/png").header("Cache-Control", "max-age=31536000, immutable");
            response.body(png.unwrap_or_default()).expect("valid response")
        })
        // Мініатюри великі, а потрібні лише у вікні налаштувань, тож кеш лишаємо браузеру.
        .register_asynchronous_uri_scheme_protocol("wallpaper", |_, request, responder| {
            thread::spawn(move || {
                let query: HashMap<String, String> = Url::parse(&request.uri().to_string()).map(|u| u.query_pairs().into_owned().collect()).unwrap_or_default();
                let size = query.get("size").and_then(|s| s.parse().ok()).unwrap_or(320).clamp(64, 1280);
                let image = query.get("file").and_then(|f| wallpaper::thumbnail(f, size));
                let response = tauri::http::Response::builder().status(if image.is_some() { 200 } else { 404 });
                let response = response.header("Content-Type", "image/png").header("Cache-Control", "max-age=3600");
                responder.respond(response.body(image.unwrap_or_default()).expect("valid response"));
            });
        })
        .invoke_handler(tauri::generate_handler![
            get_settings, set_settings, bar_state, set_panes, show_settings, restore_windows, apps, tray_items, badges, system_state, activate_window,
            minimize_window, close_window, press_tray, next_language, set_thumbnails, dock_state,
            all_apps, catalog, start_menu, launch_app, open_file, open_windows_settings, power, leave_bar, stretch_bar, toggle_desktop,
            dashboard, media_state, media_action, open_player, player_volume, set_player_volume, set_volume, quick_state, set_quick,
            autostart_state, set_autostart, update_state, install_update, wallpapers, set_wallpaper, wallpaper_colours, control_wallpaper, pick_picture, desktop_items, desktop_menu, delete_desktop_items, show_system_icons, focus_desktop, edit_desktop, load, processes, show_monitor, system_detail, developer_state, worktrees, wallpaper_stopped, stop_sessions, shutdown_wsl
        ])
        .setup(move |app| {
            let path = app.path().app_config_dir()?.join("settings.json");
            let settings = settings::load(&path);
            app.manage(Shell {
                path,
                settings: Mutex::new(settings.clone()),
                states: Mutex::default(),
                places: Mutex::default(),
                bars: Mutex::default(),
                tray: Mutex::default(),
                apps: Mutex::default(),
                tray_items: Mutex::default(),
                badges: Mutex::default(),
                system: Mutex::default(),
                primary: Mutex::default(),
                dock: Mutex::default(),
                catalog: Mutex::default(),
                media: Mutex::default(),
                desktop_items: Mutex::default(),
                hidden: Mutex::default(),
                before_bar: Mutex::default(),
                building: Mutex::default(),
            });
            let shell = app.state::<Shell>();
            *shell.bars.lock().unwrap() = Some(Bars::start(Notify(app.handle().clone()))?);
            tasks::start({
                let app = app.handle().clone();
                move |apps| {
                    *app.state::<Shell>().apps.lock().unwrap() = apps;
                    send_apps(&app);
                }
            });
            keyboard::start({
                let app = app.handle().clone();
                move || focus_bar(&app)
            });
            launcher::start({
                let app = app.handle().clone();
                move |catalog| {
                    import_pins(&app, &catalog);
                    let _ = app.emit("catalog", &catalog);
                    *app.state::<Shell>().catalog.lock().unwrap() = catalog;
                }
            });
            desktop::start({
                let app = app.handle().clone();
                move |items| {
                    let _ = app.emit("desktop-items", &items);
                    *app.state::<Shell>().desktop_items.lock().unwrap() = items;
                }
            });
            media::start({
                let app = app.handle().clone();
                move |media| {
                    let _ = app.emit("media", &media);
                    *app.state::<Shell>().media.lock().unwrap() = media;
                }
            });
            system::start({
                let app = app.handle().clone();
                move |state| {
                    let _ = app.emit("system", &state);
                    *app.state::<Shell>().system.lock().unwrap() = state;
                }
            });
            apply(app.handle(), &settings);
            update::start(app.handle().clone());
            if !quiet {
                open_settings(app.handle());
            }
            listen_for_second_launch(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("tauri app");
    app.run(|app, event| match event {
        // Закриття вікна Sill не вимикає смугу.
        RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
        RunEvent::WindowEvent { label, event: WindowEvent::Focused(false), .. } if matches!(label.as_str(), "start" | "dashboard") => hide_flyout(app, &label),
        RunEvent::WindowEvent { label, event: WindowEvent::CloseRequested { .. }, .. } => {
            if let Some(h) = app.get_webview_window(&label).and_then(|w| hwnd(&w)) {
                glass::forget(h);
            }
        }
        _ => {}
    });
}

fn listen_for_second_launch(app: AppHandle) {
    thread::spawn(move || unsafe {
        let Ok(event) = CreateEventW(None, false, false, guard::OPEN_SETTINGS) else { return };
        loop {
            WaitForSingleObject(event, INFINITE);
            open_settings(&app);
        }
    });
}
