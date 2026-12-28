//! Усе, що Sill змінює в системі, спершу потрапляє в журнал. Відновлення виконує сторож,
//! а якщо зникли обидва процеси, запис RunOnce під час наступного входу в Windows.

use crate::{
    bars::{monitor_info, monitors},
    util::{data_dir, log, write_atomic},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf, thread, time::Duration};
use windows::{
    Win32::{
        Foundation::*,
        System::Registry::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Journal {
    taskbar_state: Option<u32>,
    #[serde(default)]
    icons_hidden: bool,
    /// Прямокутник монітора -> робоча область.
    work_areas: BTreeMap<String, [i32; 4]>,
}

fn path() -> PathBuf {
    data_dir().join("recovery.json")
}

fn read() -> Option<Journal> {
    serde_json::from_str(&fs::read_to_string(path()).ok()?).ok()
}

fn write(journal: &Journal) -> std::io::Result<()> {
    write_atomic(&path(), &serde_json::to_string(journal)?)?;
    set_run_once(true);
    Ok(())
}

const RUN_ONCE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce");
const RUN_ONCE_NAME: PCWSTR = w!("SillRestore");

fn set_run_once(on: bool) {
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_ONCE, RUN_ONCE_NAME);
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        let command = HSTRING::from(format!("\"{}\" --restore", exe.display()));
        let bytes = (command.len() as u32 + 1) * 2;
        let r = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_ONCE, RUN_ONCE_NAME, REG_SZ.0, Some(command.as_ptr() as *const _), bytes);
        if r.is_err() {
            log(format!("RunOnce was not written: {r:?}"));
        }
    }
}

fn key(r: RECT) -> String {
    format!("{},{},{},{}", r.left, r.top, r.right, r.bottom)
}

/// Викликати до появи першої смуги. Наявний журнал лишився від збою і містить справжній початковий стан.
pub fn remember_work_areas() -> std::io::Result<()> {
    let mut journal = read().unwrap_or_default();
    if journal.work_areas.is_empty() {
        for m in monitors() {
            let i = monitor_info(m);
            journal.work_areas.insert(key(i.rcMonitor), [i.rcWork.left, i.rcWork.top, i.rcWork.right, i.rcWork.bottom]);
        }
        write(&journal)?;
    }
    Ok(())
}

// ---------- рідна панель завдань ----------

fn taskbars() -> Vec<HWND> {
    let mut found = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut prev = None;
        while let Ok(h) = unsafe { FindWindowExW(None, prev, class, None) } {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            // Вікно, яким ми слухаємо трей, має той самий клас.
            if pid != std::process::id() {
                found.push(h);
            }
            prev = Some(h);
        }
    }
    found
}

fn appbar(message: u32, state: u32) -> u32 {
    let mut d = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: taskbars().first().copied().unwrap_or_default(),
        lParam: LPARAM(state as isize),
        ..Default::default()
    };
    unsafe { SHAppBarMessage(message, &mut d) as u32 }
}

pub fn hide_taskbar() -> std::io::Result<()> {
    let mut journal = read().unwrap_or_default();
    if journal.taskbar_state.is_none() {
        journal.taskbar_state = Some(appbar(ABM_GETSTATE, 0));
        write(&journal)?;
    }
    // Без автоприховування схована панель і далі тримала б за собою місце.
    appbar(ABM_SETSTATE, ABS_AUTOHIDE);
    keep_taskbar_hidden();
    Ok(())
}

pub fn keep_taskbar_hidden() {
    for h in taskbars() {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                let _ = ShowWindow(h, SW_HIDE);
            }
        }
    }
}

pub fn show_taskbar() {
    let Some(mut journal) = read() else { return };
    let Some(state) = journal.taskbar_state.take() else { return };
    appbar(ABM_SETSTATE, state);
    for h in taskbars() {
        unsafe {
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        }
    }
    let _ = write(&journal);
}

// ---------- іконки столу ----------

/// Список іконок Explorer. Сховане вікно не міняє налаштувань Windows, а новий Explorer створить його видимим.
fn icon_list() -> Option<HWND> {
    let find = |parent, class| unsafe { FindWindowExW(parent, None, class, None) }.ok();
    let mut prev = None;
    let mut view = find(None, w!("Progman")).and_then(|p| find(Some(p), w!("SHELLDLL_DefView")));
    while view.is_none() {
        prev = Some(unsafe { FindWindowExW(None, prev, w!("WorkerW"), None) }.ok()?);
        view = find(prev, w!("SHELLDLL_DefView"));
    }
    find(view, w!("SysListView32"))
}

/// Іконки, які вже сховав користувач, не чіпаємо: інакше під час виходу вони б з'явилися.
pub fn hide_icons() -> std::io::Result<()> {
    let Some(list) = icon_list().filter(|&l| unsafe { IsWindowVisible(l) }.as_bool()) else { return Ok(()) };
    let mut journal = read().unwrap_or_default();
    journal.icons_hidden = true;
    write(&journal)?;
    unsafe {
        let _ = ShowWindow(list, SW_HIDE);
    }
    Ok(())
}

pub fn show_icons() {
    let Some(mut journal) = read().filter(|j| j.icons_hidden) else { return };
    if let Some(list) = icon_list() {
        unsafe {
            let _ = ShowWindow(list, SW_SHOWNA);
        }
    }
    journal.icons_hidden = false;
    let _ = write(&journal);
}

// ---------- повне відновлення ----------

/// Викликати, коли смуг уже немає. Повторний виклик нічого не змінює.
pub fn restore() {
    show_taskbar();
    show_icons();
    let Some(journal) = read() else { return };
    // Explorer перераховує робочі області асинхронно після зникнення смуг.
    thread::sleep(Duration::from_millis(500));
    for i in monitors().into_iter().map(monitor_info) {
        let Some(&[left, top, right, bottom]) = journal.work_areas.get(&key(i.rcMonitor)) else { continue };
        let mut saved = RECT { left, top, right, bottom };
        if saved != i.rcWork {
            log(format!("work area {} -> {}", key(i.rcWork), key(saved)));
            unsafe {
                let _ = SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&raw mut saved as *mut _), SPIF_SENDCHANGE);
            }
        }
    }
    let _ = fs::remove_file(path());
    set_run_once(false);
    log("restored");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_round_trip() {
        let mut j = Journal { taskbar_state: Some(1), ..Default::default() };
        j.work_areas.insert("-336,-1440,3104,0".into(), [-336, -1440, 3104, 0]);
        let text = serde_json::to_string(&j).unwrap();
        assert_eq!(serde_json::from_str::<Journal>(&text).unwrap(), j);
    }
}
