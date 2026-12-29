//! Запуск разом із Windows: запис у розділі `Run` користувача.

use crate::{guard::AUTOSTART, util::set_registry_text};
use windows::{Win32::System::Registry::*, core::*};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Тут диспетчер завдань позначає вимкнені програми, не чіпаючи самого запису.
const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const NAME: PCWSTR = w!("Sill");

fn command() -> std::io::Result<String> {
    Ok(format!("\"{}\" {AUTOSTART}", std::env::current_exe()?.display()))
}

pub fn is_on() -> bool {
    let mut value = [0u16; 1024];
    let mut size = size_of_val(&value) as u32;
    let mut approved = [0u8; 12];
    let mut approved_size = approved.len() as u32;
    unsafe {
        let found = RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, Some(value.as_mut_ptr() as *mut _), Some(&mut size));
        let _ = RegGetValueW(HKEY_CURRENT_USER, APPROVED, NAME, RRF_RT_REG_BINARY, None, Some(approved.as_mut_ptr() as *mut _), Some(&mut approved_size));
        let value = String::from_utf16_lossy(&value[..(size as usize / 2).saturating_sub(1).min(value.len())]);
        // Непарне число означає «вимкнено». Запис зі старою адресою програми теж не рахується.
        found.is_ok() && approved[0] & 1 == 0 && command().is_ok_and(|c| c == value)
    }
}

pub fn set(on: bool) -> std::result::Result<(), String> {
    let command = command().map_err(|e| e.to_string())?;
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME);
    }
    set_registry_text(RUN, NAME, on.then_some(command.as_str())).map_err(|e| e.to_string())
}
