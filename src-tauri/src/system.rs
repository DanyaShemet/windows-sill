//! Системна частина смуги: мова клавіатури, мережа, звук, мікрофон, батарея. Окремий потік.
//! Мову доводиться опитувати, решта приходить подіями.

use crate::{
    tasks,
    util::{log, process_path, window},
};
use serde::Serialize;
use std::{cell::RefCell, path::Path, sync::atomic::*, thread};
use windows::{
    Networking::Connectivity::*,
    Win32::{
        Foundation::*,
        Globalization::*,
        Media::Audio::{Endpoints::*, *},
        System::{Com::*, Diagnostics::ToolHelp::*, Power::*, Registry::*, SystemServices::*, Threading::*},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

const WM_NETWORK: u32 = WM_APP + 1;
const WM_VOLUME: u32 = WM_APP + 2;
const WM_DEVICE: u32 = WM_APP + 3;
const WM_MICROPHONE: u32 = WM_APP + 4;
const WM_SET_VOLUME: u32 = WM_APP + 5;
const TIMER_LANGUAGE: usize = 1;
/// Сила сигналу змінюється без події.
const TIMER_SIGNAL: usize = 2;
const MICROPHONE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone");

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Network {
    pub name: String,
    pub wifi: bool,
    /// 0–4, лише для Wi-Fi.
    pub bars: u8,
    pub internet: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Volume {
    pub level: u8,
    pub muted: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Battery {
    pub level: u8,
    pub plugged: bool,
    /// Скільки ще працюватиме, якщо Windows уже порахувала.
    pub minutes: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct System {
    pub language: Option<Language>,
    pub network: Option<Network>,
    pub volume: Option<Volume>,
    pub battery: Option<Battery>,
    /// Програми, які зараз слухають мікрофон.
    pub microphone: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Language {
    pub short: String,
    pub name: String,
}

struct Context {
    listener: Box<dyn Fn(System)>,
    state: System,
    enumerator: Option<IMMDeviceEnumerator>,
    endpoint: Option<IAudioEndpointVolume>,
    callback: IAudioEndpointVolumeCallback,
}

thread_local!(static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) });
static MAIN: AtomicIsize = AtomicIsize::new(0);

fn main_window() -> HWND {
    HWND(MAIN.load(Ordering::Relaxed) as *mut _)
}

fn post(message: u32) {
    unsafe {
        let _ = PostMessageW(Some(main_window()), message, WPARAM(0), LPARAM(0));
    }
}

fn update(f: impl FnOnce(&mut Context)) {
    CONTEXT.with(|c| {
        if let Ok(mut c) = c.try_borrow_mut() && let Some(c) = c.as_mut() {
            let before = c.state.clone();
            f(c);
            if c.state != before {
                (c.listener)(c.state.clone());
            }
        }
    });
}

pub fn start(listener: impl Fn(System) + Send + 'static) {
    thread::spawn(move || {
        if let Err(e) = run(Box::new(listener)) {
            log(format!("system indicators are not available: {e}"));
        }
    });
}

fn run(listener: Box<dyn Fn(System)>) -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let main = window(w!("SillSystem"), wndproc)?;
        MAIN.store(main.0 as isize, Ordering::Relaxed);
        let enumerator: Option<IMMDeviceEnumerator> = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();
        let devices: IMMNotificationClient = DeviceEvents.into();
        if let Some(e) = &enumerator {
            let _ = e.RegisterEndpointNotificationCallback(&devices);
        }
        CONTEXT.set(Some(Context { listener, state: System::default(), enumerator, endpoint: None, callback: VolumeEvents.into() }));
        if let Err(e) = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(|_| {
            post(WM_NETWORK);
            Ok(())
        })) {
            log(format!("network events are not available: {e}"));
        }
        for setting in [GUID_BATTERY_PERCENTAGE_REMAINING, GUID_ACDC_POWER_SOURCE] {
            let _ = RegisterPowerSettingNotification(HANDLE(main.0), &setting, DEVICE_NOTIFY_WINDOW_HANDLE);
        }
        thread::spawn(watch_microphone);
        for message in [WM_NETWORK, WM_DEVICE, WM_MICROPHONE] {
            post(message);
        }
        update(|c| {
            c.state.language = language();
            c.state.battery = battery();
        });
        SetTimer(Some(main), TIMER_LANGUAGE, 200, None);
        SetTimer(Some(main), TIMER_SIGNAL, 15_000, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
        drop(devices);
    }
    Ok(())
}

extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp.0 == TIMER_LANGUAGE => update(|c| c.state.language = language().or(c.state.language.take())),
        WM_TIMER | WM_NETWORK => update(|c| c.state.network = network()),
        WM_DEVICE => update(|c| {
            open_endpoint(c);
            c.state.volume = c.endpoint.as_ref().and_then(volume);
        }),
        WM_SET_VOLUME => update(|c| {
            if let Some(e) = &c.endpoint {
                unsafe {
                    let _ = e.SetMasterVolumeLevelScalar(wp.0.min(100) as f32 / 100.0, std::ptr::null());
                    let _ = e.SetMute(false, std::ptr::null());
                }
            }
        }),
        WM_VOLUME => update(|c| c.state.volume = c.endpoint.as_ref().and_then(volume)),
        WM_MICROPHONE => update(|c| c.state.microphone = microphone()),
        WM_POWERBROADCAST => update(|c| c.state.battery = battery()),
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(1)
}

// ---------- мова ----------

/// Вікно, яке справді отримує клавіші. У програм зі Store це не те вікно, що спереду.
fn focused() -> (HWND, u32) {
    unsafe {
        let front = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(front, None);
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        if GetGUIThreadInfo(thread, &mut info).is_ok() && !info.hwndFocus.is_invalid() {
            return (info.hwndFocus, GetWindowThreadProcessId(info.hwndFocus, None));
        }
        (front, thread)
    }
}

fn language() -> Option<Language> {
    let layout = unsafe { GetKeyboardLayout(focused().1) }.0 as usize;
    if layout == 0 {
        return None;
    }
    let mut locale = [0u16; 85];
    let n = unsafe { LCIDToLocaleName((layout & 0xffff) as u32, Some(&mut locale), 0) };
    if n == 0 {
        return None;
    }
    let mut name = [0u16; 128];
    let n = unsafe { GetLocaleInfoEx(PCWSTR(locale.as_ptr()), LOCALE_SNATIVELANGUAGENAME, Some(&mut name)) };
    let name = String::from_utf16_lossy(&name[..(n.max(1) - 1) as usize]);
    Some(Language { short: short(&name), name })
}

/// «українська» -> «УКР», як на рідній панелі завдань.
fn short(name: &str) -> String {
    name.chars().take(3).collect::<String>().to_uppercase()
}

pub fn next_language() {
    unsafe {
        let _ = PostMessageW(Some(focused().0), WM_INPUTLANGCHANGEREQUEST, WPARAM(INPUTLANGCHANGE_FORWARD as usize), LPARAM(HKL_NEXT as isize));
    }
}

// ---------- мережа ----------

fn network() -> Option<Network> {
    let profile = NetworkInformation::GetInternetConnectionProfile().ok()?;
    let wifi = profile.IsWlanConnectionProfile().unwrap_or(false);
    Some(Network {
        name: profile.ProfileName().map(|n| n.to_string_lossy()).unwrap_or_default(),
        wifi,
        bars: if wifi { profile.GetSignalBars().and_then(|b| b.Value()).unwrap_or(0).min(4) } else { 0 },
        internet: profile.GetNetworkConnectivityLevel() == Ok(NetworkConnectivityLevel::InternetAccess),
    })
}

// ---------- звук ----------

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeEvents;

impl IAudioEndpointVolumeCallback_Impl for VolumeEvents_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        post(WM_VOLUME);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceEvents;

impl IMMNotificationClient_Impl for DeviceEvents_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        post(WM_DEVICE);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        post(WM_DEVICE);
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

fn open_endpoint(c: &mut Context) {
    unsafe {
        if let Some(old) = c.endpoint.take() {
            let _ = old.UnregisterControlChangeNotify(&c.callback);
        }
        let device = c.enumerator.as_ref().and_then(|e| e.GetDefaultAudioEndpoint(eRender, eConsole).ok());
        c.endpoint = device.and_then(|d| d.Activate(CLSCTX_ALL, None).ok());
        if let Some(e) = &c.endpoint {
            let _ = e.RegisterControlChangeNotify(&c.callback);
        }
    }
}

pub fn set_volume(level: u8) {
    unsafe {
        let _ = PostMessageW(Some(main_window()), WM_SET_VOLUME, WPARAM(level as usize), LPARAM(0));
    }
}

fn volume(endpoint: &IAudioEndpointVolume) -> Option<Volume> {
    unsafe {
        Some(Volume { level: (endpoint.GetMasterVolumeLevelScalar().ok()? * 100.0).round() as u8, muted: endpoint.GetMute().ok()?.as_bool() })
    }
}

// ---------- батарея ----------

fn battery() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    // 128: батареї немає, 255: стан невідомий.
    (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100).then_some(Battery { level: s.BatteryLifePercent, plugged: s.ACLineStatus == 1, minutes: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime / 60) })
}

// ---------- мікрофон ----------

/// Windows сама записує, хто слухає мікрофон: час завершення дорівнює нулю, поки запис триває.
fn microphone() -> Vec<String> {
    let mut names: Vec<String> = subkeys(MICROPHONE)
        .into_iter()
        .filter(|k| k != "NonPackaged" && listening(&format!("{}\\{k}", unsafe { MICROPHONE.to_string() }.unwrap_or_default())))
        .map(|family| {
            let (name, _) = tasks::describe(&format!("{family}!App"));
            if name.is_empty() || name.contains('!') { family.split('_').next().and_then(|n| n.rsplit('.').next()).unwrap_or(&family).to_string() } else { name }
        })
        .collect();
    let desktop = format!("{}\\NonPackaged", unsafe { MICROPHONE.to_string() }.unwrap_or_default());
    for key in subkeys(PCWSTR(HSTRING::from(&desktop).as_ptr())) {
        let path = key.replace('#', "\\");
        // Після збою програми запис лишається відкритим, тому перевіряємо, чи вона ще працює.
        if listening(&format!("{desktop}\\{key}")) && is_running(&path) {
            names.push(tasks::describe(&path).0);
        }
    }
    names
}

fn listening(key: &str) -> bool {
    let mut stopped = 1u64;
    let mut size = 8u32;
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), w!("LastUsedTimeStop"), RRF_RT_REG_QWORD, None, Some(&raw mut stopped as *mut _), Some(&mut size)) };
    found.is_ok() && stopped == 0
}

fn subkeys(path: PCWSTR) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_READ, &mut key).is_err() {
            return out;
        }
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        let _ = RegCloseKey(key);
    }
    out
}

pub fn is_running(path: &str) -> bool {
    let Some(file) = Path::new(path).file_name().map(|f| f.to_string_lossy().to_lowercase()) else { return false };
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        let mut found = false;
        while more && !found {
            let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            found = String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase() == file
                && process_path(entry.th32ProcessID).is_some_and(|p| p.eq_ignore_ascii_case(path));
            more = Process32NextW(list, &mut entry).is_ok();
        }
        let _ = CloseHandle(list);
        found
    }
}

fn watch_microphone() {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, MICROPHONE, None, KEY_NOTIFY, &mut key).is_err() {
            return;
        }
        let Ok(event) = CreateEventW(None, false, false, None) else { return };
        while RegNotifyChangeKeyValue(key, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, Some(event), true).is_ok() {
            WaitForSingleObject(event, INFINITE);
            post(WM_MICROPHONE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_is_shortened_like_the_taskbar_does() {
        assert_eq!(short("українська"), "УКР");
        assert_eq!(short("English"), "ENG");
    }
}
