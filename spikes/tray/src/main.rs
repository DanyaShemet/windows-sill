//! Прототип 2: іконки трея. `own` приймає повідомлення трея власним вікном і пересилає їх Explorer,
//! `uia` читає те саме через UI Automation. `click <exe> left|right` звертається до запущеного `own`.

mod ui;
mod uia;

use std::{cell::RefCell, collections::HashSet, env, fs, path::PathBuf, time::{Duration, Instant}};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

const TITLE: PCWSTR = w!("Sill tray");
const OUR_COMMAND: usize = 0x5111;
const TIMER_TOP: usize = 1;
const TIMER_END: usize = 2;
const ICON: i32 = 48;

#[derive(Clone, Default)]
struct Item {
    hwnd: u32,
    uid: u32,
    guid: [u8; 16],
    callback: u32,
    icon: u32,
    /// Власна копія: програма може знищити оригінал одразу після оновлення.
    copy: usize,
    tip: String,
    hidden: bool,
    version: u32,
    exe: String,
    updates: u32,
    icon_changes: u32,
    balloons: u32,
}

#[derive(Default)]
struct Tray {
    items: Vec<Item>,
    appbar_messages: u32,
    other_messages: u32,
}

thread_local!(static TRAY: RefCell<Tray> = RefCell::default());

fn main() -> Result<()> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };
    let args: Vec<String> = env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    match arg(0) {
        Some("own") => own(arg(1).and_then(|s| s.parse().ok()).unwrap_or(30), PathBuf::from(arg(2).unwrap_or("tray-out"))),
        Some("click") => click(arg(1).unwrap_or(""), arg(2) == Some("right")),
        Some("mouse") => mouse(arg(1).unwrap_or(""), arg(2) == Some("right")),
        Some("uia") => uia::list(),
        _ => {
            eprintln!("spike-tray own [seconds] [out-dir] | click <exe> left|right | mouse <exe> left|right | uia");
            Ok(())
        }
    }
}

pub fn exe_of(hwnd: HWND) -> (u32, String) {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return (pid, "?".into()) };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let _ = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(p);
        (pid, String::from_utf16_lossy(&buf[..len as usize]).rsplit('\\').next().unwrap_or("?").to_string())
    }
}

fn hwnd(raw: u32) -> HWND {
    HWND(raw as i32 as isize as *mut _)
}

/// Справжня панель Explorer, навіть коли наше вікно стоїть перед нею.
fn real_tray() -> Option<HWND> {
    let mut prev = None;
    while let Ok(h) = unsafe { FindWindowExW(None, prev, w!("Shell_TrayWnd"), None) } {
        if exe_of(h).1.eq_ignore_ascii_case("explorer.exe") {
            return Some(h);
        }
        prev = Some(h);
    }
    None
}

fn own(seconds: u32, out: PathBuf) -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("Shell_TrayWnd");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance.into(), lpszClassName: class, ..Default::default() });
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, TITLE, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)?;
        // Програми з вищими правами інакше не зможуть надіслати нам WM_COPYDATA, і навпаки.
        let _ = ChangeWindowMessageFilterEx(h, WM_COPYDATA, MSGFLT_ALLOW, None);
        to_front(h);
        println!("first_in_search={}", FindWindowW(class, None)? == h);
        SetTimer(Some(h), TIMER_TOP, 100, None);
        SetTimer(Some(h), TIMER_END, seconds * 1000, None);
        SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0))?;
        ui::create()?;
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
    report(&out)
}

/// Поки існує чужий Shell_TrayWnd, новий Explorer не розсилає TaskbarCreated. Робимо це за нього.
fn watch_explorer() {
    thread_local!(static LAST: std::cell::Cell<isize> = const { std::cell::Cell::new(0) });
    let Some(now) = real_tray().map(|h| h.0 as isize) else { return };
    let last = LAST.replace(now);
    if last != 0 && last != now {
        println!("new explorer: announcing TaskbarCreated");
        unsafe {
            let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
        }
    }
}

fn to_front(h: HWND) {
    unsafe {
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_COPYDATA => {
                let cd = &*(lp.0 as *const COPYDATASTRUCT);
                let bytes = std::slice::from_raw_parts(cd.lpData as *const u8, cd.cbData as usize);
                if cd.dwData == OUR_COMMAND {
                    return LRESULT(command(bytes) as isize);
                }
                let known = match cd.dwData {
                    1 => TRAY.with_borrow_mut(|t| notify(t, bytes)),
                    0 => {
                        TRAY.with_borrow_mut(|t| t.appbar_messages += 1);
                        false
                    }
                    _ => {
                        TRAY.with_borrow_mut(|t| t.other_messages += 1);
                        false
                    }
                };
                let forwarded = real_tray().map_or(LRESULT(0), |r| {
                    let mut result = 0usize;
                    SendMessageTimeoutW(r, msg, wp, lp, SMTO_ABORTIFHUNG, 2000, Some(&mut result));
                    LRESULT(result as isize)
                });
                // На повторний NIM_ADD Explorer відповідає помилкою, бо іконка в нього вже є.
                if known { LRESULT(1) } else { forwarded }
            }
            WM_TIMER if wp.0 == TIMER_TOP => {
                if FindWindowW(w!("Shell_TrayWnd"), None).ok() != Some(h) {
                    to_front(h);
                }
                watch_explorer();
                LRESULT(0)
            }
            WM_TIMER => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, msg, wp, lp),
        }
    }
}

/// Розбирає `{ magic, message, NOTIFYICONDATAW }`. Дескриптори тут завжди 32-бітні.
fn notify(tray: &mut Tray, b: &[u8]) -> bool {
    let u32_at = |o: usize| b.get(8 + o..12 + o).map_or(0, |s| u32::from_le_bytes(s.try_into().unwrap()));
    let text = |o: usize, chars: usize| {
        let units: Vec<u16> = b.get(8 + o..8 + o + chars * 2).unwrap_or(&[]).as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
        String::from_utf16_lossy(&units)
    };
    if b.len() < 32 {
        return false;
    }
    let message = NOTIFY_ICON_MESSAGE(u32::from_le_bytes(b[4..8].try_into().unwrap()));
    let flags = NOTIFY_ICON_DATA_FLAGS(u32_at(12));
    let mut guid = [0u8; 16];
    if flags.contains(NIF_GUID) && let Some(g) = b.get(8 + 936..8 + 952) {
        guid.copy_from_slice(g);
    }
    let (owner, uid) = (u32_at(4), u32_at(8));
    let found = tray.items.iter().position(|i| if guid != [0; 16] { i.guid == guid } else { i.hwnd == owner && i.uid == uid });
    if message == NIM_DELETE {
        return found.map(|i| tray.items.remove(i)).is_some();
    }
    if message == NIM_SETVERSION {
        if let Some(i) = found {
            tray.items[i].version = u32_at(800);
        }
        return found.is_some();
    }
    if message != NIM_ADD && message != NIM_MODIFY {
        return false;
    }
    let index = found.unwrap_or_else(|| {
        tray.items.push(Item { exe: exe_of(hwnd(owner)).1, ..Default::default() });
        tray.items.len() - 1
    });
    let item = &mut tray.items[index];
    (item.hwnd, item.uid, item.guid) = (owner, uid, guid);
    item.updates += 1;
    if flags.contains(NIF_MESSAGE) {
        item.callback = u32_at(16);
    }
    if flags.contains(NIF_ICON) {
        item.icon_changes += u32::from(item.icon != 0 && item.icon != u32_at(20));
        item.icon = u32_at(20);
        unsafe {
            if item.copy != 0 {
                let _ = DestroyIcon(HICON(item.copy as *mut _));
            }
            item.copy = CopyIcon(HICON(hwnd(item.icon).0)).map_or(0, |i| i.0 as usize);
        }
    }
    if flags.contains(NIF_TIP) {
        item.tip = text(24, 128);
    }
    if flags.contains(NIF_STATE) && u32_at(284) & NIS_HIDDEN.0 != 0 {
        item.hidden = u32_at(280) & NIS_HIDDEN.0 != 0;
    }
    if flags.contains(NIF_INFO) && !text(288, 256).is_empty() {
        item.balloons += 1;
    }
    true
}

fn report(out: &PathBuf) -> Result<()> {
    fs::create_dir_all(out).map_err(|_| Error::from_thread())?;
    TRAY.with_borrow(|t| {
        println!("icons={} appbar_messages={} other_messages={}", t.items.len(), t.appbar_messages, t.other_messages);
        for (n, i) in t.items.iter().enumerate() {
            let saved = save_icon(HICON(i.copy as *mut _), &out.join(format!("{n:02}-{}.bmp", i.exe)));
            println!(
                "{n:02} {} v{} hidden={} icon={} updates={} icon_changes={} balloons={} tip_chars={}",
                i.exe, i.version, i.hidden, if saved { "ok" } else { "none" }, i.updates, i.icon_changes, i.balloons, i.tip.chars().count()
            );
        }
    });
    Ok(())
}

/// Малює іконку на сірому тлі й пише 32-бітний BMP.
fn save_icon(icon: HICON, path: &PathBuf) -> bool {
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: ICON, biHeight: -ICON, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return false };
        let old = SelectObject(dc, bmp.into());
        FillRect(dc, &RECT { left: 0, top: 0, right: ICON, bottom: ICON }, HBRUSH(GetStockObject(GRAY_BRUSH).0));
        let ok = !icon.is_invalid() && DrawIconEx(dc, 0, 0, icon, ICON, ICON, 0, None, DI_NORMAL).is_ok();
        if ok {
            let size = (ICON * ICON * 4) as usize;
            let mut file = Vec::from(*b"BM");
            file.extend((54 + size as u32).to_le_bytes());
            file.extend(0u32.to_le_bytes());
            file.extend(54u32.to_le_bytes());
            file.extend(std::slice::from_raw_parts(&raw const info.bmiHeader as *const u8, 40));
            file.extend(std::slice::from_raw_parts(bits as *const u8, size));
            let _ = fs::write(path, file);
        }
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        ok
    }
}

// ---------- кліки ----------

/// Виконується в процесі `own`: лише він знає вікно, номер повідомлення і версію протоколу.
fn command(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    let Some((exe, button)) = text.split_once('|') else { return 0 };
    let Some(index) = visible().iter().position(|i| i.exe.to_lowercase().contains(&exe.to_lowercase())) else { return 0 };
    if button == "where" {
        return index + 1;
    }
    press(&visible()[index], button == "right") as usize
}

fn visible() -> Vec<Item> {
    TRAY.with_borrow(|t| t.items.iter().filter(|i| !i.hidden).cloned().collect())
}

fn press(item: &Item, right: bool) -> bool {
    let mut at = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut at);
    }
    let v4 = item.version >= 4 || env::var("SPIKE_FORCE_V4").is_ok_and(|e| item.exe.contains(&e));
    let post = |event: u32| {
        let (wp, lp) = if v4 {
            (((at.y as u16 as usize) << 16) | at.x as u16 as usize, (item.uid << 16 | event) as isize)
        } else {
            (item.uid as usize, event as isize)
        };
        unsafe { PostMessageW(Some(hwnd(item.hwnd)), item.callback, WPARAM(wp), LPARAM(lp)) }.is_ok()
    };
    unsafe {
        let _ = AllowSetForegroundWindow(exe_of(hwnd(item.hwnd)).0);
    }
    post(WM_MOUSEMOVE);
    if right {
        post(WM_RBUTTONDOWN) & post(WM_RBUTTONUP) & (!v4 || post(WM_CONTEXTMENU))
    } else {
        post(WM_LBUTTONDOWN) & post(WM_LBUTTONUP) & (!v4 || post(NIN_SELECT))
    }
}

fn visible_windows() -> HashSet<isize> {
    extern "system" fn push(h: HWND, out: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                (*(out.0 as *mut HashSet<isize>)).insert(h.0 as isize);
            }
        }
        TRUE
    }
    let mut out = HashSet::new();
    unsafe {
        let _ = EnumWindows(Some(push), LPARAM(&raw mut out as isize));
    }
    out
}

fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

fn ask(exe: &str, what: &str) -> Result<usize> {
    let payload = format!("{exe}|{what}");
    let cd = COPYDATASTRUCT { dwData: OUR_COMMAND, cbData: payload.len() as u32, lpData: payload.as_ptr() as *mut _ };
    unsafe {
        let ours = FindWindowW(w!("Shell_TrayWnd"), TITLE)?;
        Ok(SendMessageW(ours, WM_COPYDATA, None, Some(LPARAM(&raw const cd as isize))).0 as usize)
    }
}

fn click(exe: &str, right: bool) -> Result<()> {
    observe(exe, right, || Ok(ask(exe, if right { "right" } else { "left" })? != 0))
}

/// Справжній клік мишею по нашій стрічці: лише так ми маємо право передати фокус програмі.
fn mouse(exe: &str, right: bool) -> Result<()> {
    let mut old = POINT::default();
    unsafe { GetCursorPos(&mut old)? };
    observe(exe, right, || {
        let index = ask(exe, "where")?;
        if index == 0 {
            return Ok(false);
        }
        let at = ui::center(index - 1)?;
        let (down, up) = if right { (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP) } else { (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP) };
        unsafe {
            SetCursorPos(at.x, at.y)?;
            std::thread::sleep(Duration::from_millis(120));
            mouse_event(down, 0, 0, 0, 0);
            mouse_event(up, 0, 0, 0, 0);
        }
        Ok(true)
    })?;
    unsafe { SetCursorPos(old.x, old.y) }
}

/// Виконує дію і показує, які вікна після цього з'явилися або отримали фокус.
fn observe(exe: &str, right: bool, action: impl FnOnce() -> Result<bool>) -> Result<()> {
    unsafe {
        let before = visible_windows();
        let focus = GetForegroundWindow();
        let sent = action()?;
        let start = Instant::now();
        let mut new = Vec::new();
        while new.is_empty() && GetForegroundWindow() == focus && start.elapsed() < Duration::from_millis(2500) {
            std::thread::sleep(Duration::from_millis(40));
            new = visible_windows().difference(&before).copied().collect();
        }
        std::thread::sleep(Duration::from_millis(300));
        new = visible_windows().difference(&before).copied().collect();
        println!("{exe} {} sent={sent} after={}ms", if right { "right" } else { "left" }, start.elapsed().as_millis());
        for h in &new {
            let h = HWND(*h as *mut _);
            println!("  new window: {} class={}", exe_of(h).1, class_of(h));
            if right {
                let _ = PostMessageW(Some(h), WM_KEYDOWN, WPARAM(0x1B), LPARAM(0));
            }
        }
        let now = GetForegroundWindow();
        println!("  foreground: {} -> {}", exe_of(focus).1, exe_of(now).1);
    }
    Ok(())
}
