//! Сторожовий процес. Зазвичай він батько оболонки, тому `taskkill /T` на оболонку його не зачіпає.

use crate::{recovery, tray::explorer_taskbar, util::log};
use std::{
    env,
    os::windows::io::AsRawHandle,
    process::Command,
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        System::Threading::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

const RUNNING: PCWSTR = w!("Local\\SillRunning");
const RESTORING: PCWSTR = w!("Local\\SillRestoring");
pub const OPEN_SETTINGS: PCWSTR = w!("Local\\SillOpenSettings");

const QUIT: PCWSTR = w!("Local\\SillQuit");
pub const AUTOSTART: &str = "--autostart";

/// Закриває Sill, який працює, і чекає, доки сторож поверне Windows звичний вигляд.
pub fn quit() {
    unsafe {
        if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, QUIT) {
            let _ = SetEvent(event);
        }
        for _ in 0..100 {
            let Ok(mutex) = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, RUNNING) else { break };
            let _ = CloseHandle(mutex);
            thread::sleep(Duration::from_millis(100));
        }
    }
    recovery::restore();
}

/// `quiet`: разом із Windows запускаємося без вікна налаштувань.
pub const QUIET: &str = "--quiet";

pub fn launch(quiet: bool) {
    unsafe {
        let mutex = CreateMutexW(None, false, RUNNING);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Другий запуск лише показує вікно Sill, яке вже працює.
            if !quiet && let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, OPEN_SETTINGS) {
                let _ = SetEvent(event);
            }
            return;
        }
        if quiet {
            wait_for_taskbar();
        }
        // Журнал від попереднього збою: спершу повертаємо звичайний стан.
        one_at_a_time(recovery::restore);
        let exe = env::current_exe().expect("path to sill.exe");
        match Command::new(exe).args(["--shell", &std::process::id().to_string()]).args(quiet.then_some(QUIET)).spawn() {
            Ok(child) => watch(HANDLE(child.as_raw_handle())),
            Err(e) => log(format!("shell did not start: {e}")),
        }
        drop(mutex);
    }
}

/// Запис `RunOnce` під час входу. Автозапуск може випередити його: тоді відновлення забрало б екран у Sill, який уже працює.
pub fn restore_at_sign_in() {
    one_at_a_time(|| match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, RUNNING) } {
        Ok(mutex) => {
            let _ = unsafe { CloseHandle(mutex) };
            recovery::keep_run_once();
        }
        Err(_) => recovery::restore(),
    });
}

/// Сторож і `RunOnce` стартують майже разом, а журнал у них один.
fn one_at_a_time(f: impl FnOnce()) {
    unsafe {
        let mutex = CreateMutexW(None, false, RESTORING).ok();
        if let Some(m) = mutex {
            WaitForSingleObject(m, 10_000);
        }
        f();
        if let Some(m) = mutex {
            let _ = ReleaseMutex(m);
            let _ = CloseHandle(m);
        }
    }
}

/// Одразу після входу рідної панелі ще немає, а її стан треба запам'ятати, щоб потім повернути.
fn wait_for_taskbar() {
    const LIMIT: Duration = Duration::from_secs(30);
    /// Нова панель ще мить дочитує свої параметри.
    const SETTLE: Duration = Duration::from_millis(500);
    let ready = || explorer_taskbar().is_some_and(|h| unsafe { IsWindowVisible(h) }.as_bool());
    if ready() {
        return;
    }
    let started = Instant::now();
    while !ready() && started.elapsed() < LIMIT {
        thread::sleep(Duration::from_millis(50));
    }
    thread::sleep(SETTLE);
    log(format!("waited {} ms for the taskbar", started.elapsed().as_millis()));
}

/// Заміна сторожа, який зник раніше за оболонку.
pub fn attach(shell: u32) {
    unsafe {
        let _mutex = CreateMutexW(None, false, RUNNING);
        match OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, shell) {
            Ok(handle) => watch(handle),
            Err(_) => recovery::restore(),
        }
    }
}

fn watch(shell: HANDLE) {
    unsafe {
        if RegisterHotKey(None, 1, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, u32::from(VK_Q.0)).is_err() {
            log("emergency hotkey is taken by another app");
        }
        let stop = CreateEventW(None, false, false, QUIT).ok();
        let handles: Vec<HANDLE> = [Some(shell), stop].into_iter().flatten().collect();
        loop {
            let woken = MsgWaitForMultipleObjects(Some(&handles), false, INFINITE, QS_ALLINPUT);
            if woken == WAIT_OBJECT_0 {
                break;
            }
            if stop.is_some() && woken.0 == WAIT_OBJECT_0.0 + 1 {
                log("asked to quit");
                let _ = TerminateProcess(shell, 0);
            }
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_HOTKEY {
                    log("emergency hotkey");
                    let _ = TerminateProcess(shell, 1);
                }
            }
        }
    }
    recovery::restore();
}

/// Стежить зі сторони оболонки: якщо сторож зник, запускає нового.
pub fn keep_alive(guard: u32) {
    thread::spawn(move || {
        let mut handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, guard) }.map(|h| h.0 as usize).ok();
        loop {
            if let Some(h) = handle {
                unsafe { WaitForSingleObject(HANDLE(h as *mut _), INFINITE) };
                log("guard is gone, starting a new one");
            }
            thread::sleep(Duration::from_millis(300));
            let child = env::current_exe().and_then(|exe| Command::new(exe).args(["--guard", &std::process::id().to_string()]).spawn());
            handle = child.as_ref().ok().map(|c| c.as_raw_handle() as usize);
            // Дескриптор має жити, поки ми на ньому чекаємо.
            std::mem::forget(child);
            if handle.is_none() {
                thread::sleep(Duration::from_secs(5));
            }
        }
    });
}
