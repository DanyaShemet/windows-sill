//! Прототип 4: приховування рідної панелі завдань, клавіша Win, гарантоване відновлення.
//!
//! `run` є сторожем: він запускає `shell` як дочірній процес і відновлює панель, коли той зникає.
//! Якщо зникає сам сторож, відновлює `shell`. Якщо зникли обидва, лишається журнал для `restore`.

use std::{
    env, fs,
    path::PathBuf,
    process::{Command, ExitCode},
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{
            Accessibility::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*,
        },
    },
    core::*,
};

const OUR_INPUT: usize = 0x5111_0001;
const MASK_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
const TIMER_REHIDE: usize = 1;

static WIN_DOWN: AtomicBool = AtomicBool::new(false);
static WIN_COMBO: AtomicBool = AtomicBool::new(false);
static WIN_TAPS: AtomicU32 = AtomicU32::new(0);
static REHIDES: AtomicU32 = AtomicU32::new(0);

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("run") => watchdog(args.get(1).and_then(|s| s.parse().ok())),
        Some("shell") => shell(args[1].parse().expect("pid"), args.get(2).and_then(|s| s.parse().ok())),
        Some("restore") => restore(),
        Some("status") => {
            print_status();
            Ok(())
        }
        Some("set-state") => {
            set_appbar_state(args[1].parse().expect("0 or 1"));
            Ok(())
        }
        Some("test-win") => test_win(),
        _ => {
            eprintln!("spike-taskbar run [seconds] | restore | status | test-win");
            return ExitCode::FAILURE;
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

// ---------- стан панелі ----------

fn journal() -> PathBuf {
    let dir = PathBuf::from(env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA")).join("SillSpike");
    fs::create_dir_all(&dir).expect("journal dir");
    dir.join("taskbar-state.txt")
}

fn taskbars() -> Vec<HWND> {
    let mut found = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut prev = None;
        while let Ok(h) = unsafe { FindWindowExW(None, prev, class, None) } {
            found.push(h);
            prev = Some(h);
        }
    }
    found
}

fn appbar_data() -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() }
}

fn appbar_state() -> u32 {
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut appbar_data()) as u32 }
}

fn set_appbar_state(state: u32) {
    let mut data = appbar_data();
    data.hWnd = taskbars().first().copied().unwrap_or_default();
    data.lParam = LPARAM(state as isize);
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut data) };
}

fn hide() -> Result<()> {
    let path = journal();
    // Журнал від попереднього збою містить справжній початковий стан, його не перезаписуємо.
    if !path.exists() {
        fs::write(&path, appbar_state().to_string()).map_err(|_| Error::from_thread())?;
    }
    set_appbar_state(ABS_AUTOHIDE);
    hide_windows();
    Ok(())
}

fn hide_windows() -> bool {
    let mut changed = false;
    for h in taskbars() {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                let _ = ShowWindow(h, SW_HIDE);
                changed = true;
            }
        }
    }
    changed
}

fn restore() -> Result<()> {
    let path = journal();
    if let Some(state) = fs::read_to_string(&path).ok().and_then(|s| s.trim().parse().ok()) {
        set_appbar_state(state);
    }
    for h in taskbars() {
        unsafe {
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        }
    }
    let _ = fs::remove_file(path);
    Ok(())
}

fn print_status() {
    println!("appbar_state={} journal={}", appbar_state(), journal().exists());
    for h in taskbars() {
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(h, &mut r);
            println!("taskbar {:?} visible={} rect={},{},{},{}", h.0, IsWindowVisible(h).as_bool(), r.left, r.top, r.right, r.bottom);
        }
    }
}

// ---------- процеси ----------

fn watchdog(seconds: Option<u64>) -> Result<()> {
    let mut cmd = Command::new(env::current_exe().expect("exe"));
    cmd.arg("shell").arg(std::process::id().to_string());
    if let Some(s) = seconds {
        cmd.arg(s.to_string());
    }
    unsafe {
        RegisterHotKey(None, 1, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_F12.0 as u32)?;
    }
    let mut child = cmd.spawn().expect("spawn shell");
    println!("watchdog={} shell={} emergency=Ctrl+Alt+Shift+F12", std::process::id(), child.id());
    use std::os::windows::io::AsRawHandle;
    let handle = HANDLE(child.as_raw_handle());
    unsafe {
        loop {
            let r = MsgWaitForMultipleObjects(Some(&[handle]), false, INFINITE, QS_ALLINPUT);
            if r == WAIT_OBJECT_0 {
                break;
            }
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_HOTKEY {
                    println!("emergency hotkey");
                    let _ = child.kill();
                }
            }
        }
    }
    let status = child.wait();
    restore()?;
    println!("shell ended ({status:?}), taskbar restored");
    Ok(())
}

fn shell(watchdog_pid: u32, seconds: Option<u64>) -> Result<()> {
    unsafe {
        let parent = OpenProcess(PROCESS_SYNCHRONIZE, false, watchdog_pid)?;
        let parent_raw = parent.0 as usize;
        thread::spawn(move || {
            WaitForSingleObject(HANDLE(parent_raw as *mut _), INFINITE);
            let _ = restore();
            std::process::exit(2);
        });

        // Отримує TaskbarCreated після перезапуску Explorer: broadcast не доходить до message-only вікон.
        let instance = GetModuleHandleW(None)?;
        let class = w!("SillSpikeTaskbar");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, class, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)?;

        hide()?;
        SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_show), 0, 0, WINEVENT_OUTOFCONTEXT);
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), Some(instance.into()), 0)?;
        if let Some(s) = seconds {
            SetTimer(Some(hwnd), 2, (s * 1000) as u32, None);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
        println!("win_taps={} rehides={}", WIN_TAPS.load(Relaxed), REHIDES.load(Relaxed));
    }
    restore()
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    static TASKBAR_CREATED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let created = *TASKBAR_CREATED.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    unsafe {
        match msg {
            m if m == created => {
                println!("TaskbarCreated");
                set_appbar_state(ABS_AUTOHIDE);
                hide_windows();
                // Explorer ще раз показує панель під час власної ініціалізації.
                SetTimer(Some(hwnd), TIMER_REHIDE, 1500, None);
                LRESULT(0)
            }
            WM_TIMER if wp.0 == TIMER_REHIDE => {
                let _ = KillTimer(Some(hwnd), TIMER_REHIDE);
                hide_windows();
                LRESULT(0)
            }
            WM_TIMER | WM_CLOSE | WM_ENDSESSION => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

extern "system" fn on_show(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || !taskbars().contains(&hwnd) {
        return;
    }
    if hide_windows() {
        REHIDES.fetch_add(1, Relaxed);
    }
}

// ---------- клавіша Win ----------

fn key(vk: VIRTUAL_KEY, up: bool, tag: usize) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    if vk == VK_LWIN || vk == VK_RWIN {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, dwExtraInfo: tag, ..Default::default() } },
    }
}

fn send(keys: &[INPUT]) {
    unsafe { SendInput(keys, size_of::<INPUT>() as i32) };
}

extern "system" fn on_key(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let info = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        if code == HC_ACTION as i32 && info.dwExtraInfo != OUR_INPUT {
            let vk = VIRTUAL_KEY(info.vkCode as u16);
            let up = info.flags.contains(LLKHF_UP);
            if vk == VK_LWIN || vk == VK_RWIN {
                if !up {
                    if !WIN_DOWN.swap(true, Relaxed) {
                        WIN_COMBO.store(false, Relaxed);
                    }
                } else if WIN_DOWN.swap(false, Relaxed) && !WIN_COMBO.load(Relaxed) {
                    WIN_TAPS.fetch_add(1, Relaxed);
                    println!("win tap -> our Start");
                    // Чужа клавіша між натисканням і відпусканням Win не дає системі відкрити «Пуск».
                    send(&[key(MASK_KEY, false, OUR_INPUT), key(MASK_KEY, true, OUR_INPUT), key(vk, true, OUR_INPUT)]);
                    return LRESULT(1);
                }
            } else if !up && WIN_DOWN.load(Relaxed) {
                WIN_COMBO.store(true, Relaxed);
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }
}

// ---------- самоперевірка Win ----------

fn foreground_process() -> String {
    process_of(unsafe { GetForegroundWindow() })
}

fn process_of(hwnd: HWND) -> String {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return "?".into() };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let _ = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(p);
        String::from_utf16_lossy(&buf[..len as usize]).rsplit('\\').next().unwrap_or("?").to_string()
    }
}

fn wait_foreground(names: &[&str]) -> Option<String> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(2500) {
        let p = foreground_process();
        if names.iter().any(|n| p.eq_ignore_ascii_case(n)) {
            return Some(p);
        }
        thread::sleep(Duration::from_millis(50));
    }
    None
}

/// Видимий діалог `#32770` процесу Explorer, тобто «Виконати».
fn run_dialog() -> Option<HWND> {
    let mut prev = None;
    while let Ok(h) = unsafe { FindWindowExW(None, prev, w!("#32770"), None) } {
        if unsafe { IsWindowVisible(h) }.as_bool() && process_of(h).eq_ignore_ascii_case("explorer.exe") {
            return Some(h);
        }
        prev = Some(h);
    }
    None
}

/// Натискає Win, потім Win+R, і повідомляє, що відкрилося.
fn test_win() -> Result<()> {
    println!("before: {}", foreground_process());
    send(&[key(VK_LWIN, false, 0), key(VK_LWIN, true, 0)]);
    let start = wait_foreground(&["StartMenuExperienceHost.exe", "SearchHost.exe"]);
    println!("Win tap: windows_start_opened={}", start.is_some());
    if start.is_some() {
        send(&[key(VK_ESCAPE, false, 0), key(VK_ESCAPE, true, 0)]);
        thread::sleep(Duration::from_millis(600));
    }
    send(&[key(VK_LWIN, false, 0), key(VK_R, false, 0), key(VK_R, true, 0), key(VK_LWIN, true, 0)]);
    let start = Instant::now();
    let mut dialog = None;
    while dialog.is_none() && start.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(50));
        dialog = run_dialog();
    }
    println!("Win+R: run_dialog_opened={} after={}ms", dialog.is_some(), start.elapsed().as_millis());
    if let Some(h) = dialog {
        unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))? };
    }
    let stuck = unsafe { GetAsyncKeyState(VK_LWIN.0 as i32) } < 0;
    println!("win_key_stuck={stuck}");
    Ok(())
}
