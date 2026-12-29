//! Сторожовий процес. Зазвичай він батько оболонки, тому `taskkill /T` на оболонку його не зачіпає.

use crate::{recovery, util::log};
use std::{env, os::windows::io::AsRawHandle, process::Command, thread, time::Duration};
use windows::{
    Win32::{
        Foundation::*,
        System::Threading::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

const RUNNING: PCWSTR = w!("Local\\SillRunning");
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
        // Журнал від попереднього збою: спершу повертаємо звичайний стан.
        recovery::restore();
        let exe = env::current_exe().expect("path to sill.exe");
        match Command::new(exe).args(["--shell", &std::process::id().to_string()]).args(quiet.then_some(QUIET)).spawn() {
            Ok(child) => watch(HANDLE(child.as_raw_handle())),
            Err(e) => log(format!("shell did not start: {e}")),
        }
        drop(mutex);
    }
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
