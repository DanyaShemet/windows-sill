//! Дані дашборда й віджетів: Wi-Fi, Bluetooth, «не турбувати», процесор і пам'ять. Читаються на вимогу, доки їх видно.

use crate::util::text;
use serde::{Deserialize, Serialize};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::{
    Devices::Radios::*,
    Win32::{
        Foundation::*,
        System::{Com::*, SystemInformation::*, Threading::GetSystemTimes},
    },
    core::*,
};

/// `None`: у комп'ютера цього немає або стан невідомий.
#[derive(Clone, Debug, Serialize)]
pub struct Quick {
    wifi: Option<bool>,
    bluetooth: Option<bool>,
    focus: Option<bool>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Load {
    /// Потребує двох вимірювань, тому першого разу немає.
    cpu: Option<u8>,
    memory: Option<Memory>,
}

/// Байти.
#[derive(Clone, Debug, Serialize)]
pub struct Memory {
    used: u64,
    total: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Toggle {
    Wifi,
    Bluetooth,
    Focus,
}

pub fn read() -> Quick {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let state = |kind| radio(kind).ok()?.State().ok().filter(|s| *s != RadioState::Disabled).map(|s| s == RadioState::On);
    Quick { wifi: state(RadioKind::WiFi), bluetooth: state(RadioKind::Bluetooth), focus: focus().ok() }
}

pub fn load() -> Load {
    Load { cpu: cpu(), memory: memory() }
}

pub fn set(toggle: Toggle, on: bool) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let kind = match toggle {
        Toggle::Wifi => RadioKind::WiFi,
        Toggle::Bluetooth => RadioKind::Bluetooth,
        Toggle::Focus => return set_focus(on),
    };
    let access = radio(kind)?.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.join()?;
    if access == RadioAccessStatus::Allowed { Ok(()) } else { Err(E_ACCESSDENIED.into()) }
}

fn radio(kind: RadioKind) -> Result<Radio> {
    Radio::GetRadiosAsync()?.join()?.into_iter().find(|r| r.Kind().is_ok_and(|k| k == kind)).ok_or_else(Error::empty)
}

// ---------- не турбувати ----------

/// Недокументований об'єкт панелі сповіщень. Офіційний `FocusSessionManager` вимагає дозволу Microsoft.
const QUIET_HOURS: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
const EVERYTHING: PCWSTR = w!("Microsoft.QuietHoursProfile.Unrestricted");
const PRIORITY: PCWSTR = w!("Microsoft.QuietHoursProfile.PriorityOnly");

#[interface("6bff4732-81ec-4ffb-ae67-b6c1bc29631f")]
unsafe trait IQuietHours: IUnknown {
    fn profile(&self, id: *mut PWSTR) -> HRESULT;
    fn set_profile(&self, id: PCWSTR) -> HRESULT;
}

fn quiet_hours() -> Result<IQuietHours> {
    unsafe { CoCreateInstance(&QUIET_HOURS, None, CLSCTX_LOCAL_SERVER | CLSCTX_INPROC_SERVER) }
}

fn focus() -> Result<bool> {
    let mut id = PWSTR::null();
    unsafe {
        quiet_hours()?.profile(&mut id).ok()?;
        Ok(text(id) != EVERYTHING.to_string().unwrap_or_default())
    }
}

fn set_focus(on: bool) -> Result<()> {
    unsafe { quiet_hours()?.set_profile(if on { PRIORITY } else { EVERYTHING }).ok() }
}

// ---------- навантаження ----------

struct Times {
    idle: u64,
    /// Час ядра вже містить простій.
    total: u64,
    at: Instant,
    busy: Option<u8>,
}

fn cpu() -> Option<u8> {
    static LAST: Mutex<Option<Times>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    // Дашборд і віджети питають незалежно, а за частку секунди вимірювання неточне.
    if let Some(l) = last.as_ref().filter(|l| l.at.elapsed() < Duration::from_millis(700)) {
        return l.busy;
    }
    let (mut idle, mut kernel, mut user) = Default::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
    let ticks = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    let mut now = Times { idle: ticks(idle), total: ticks(kernel) + ticks(user), at: Instant::now(), busy: None };
    // Після перерви це було б середнє за весь час, поки ніхто не питав.
    now.busy = last.as_ref().filter(|l| l.at.elapsed() < Duration::from_secs(5)).and_then(|l| busy(now.idle - l.idle, now.total - l.total));
    let value = now.busy;
    *last = Some(now);
    value
}

fn busy(idle: u64, total: u64) -> Option<u8> {
    (total > 0).then(|| (100 - (idle.min(total) * 100 + total / 2) / total) as u8)
}

fn memory() -> Option<Memory> {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m).ok()? };
    Some(Memory { used: m.ullTotalPhys - m.ullAvailPhys, total: m.ullTotalPhys })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_share_of_time() {
        assert_eq!(busy(100, 100), Some(0));
        assert_eq!(busy(0, 100), Some(100));
        assert_eq!(busy(69, 100), Some(31));
        assert_eq!(busy(0, 0), None);
    }
}
