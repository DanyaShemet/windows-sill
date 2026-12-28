//! Гучність окремих програм. Стан читається на вимогу, доки список видно.

use crate::{tasks, util::process_path};
use serde::Serialize;
use std::{collections::HashMap, sync::Mutex};
use windows::{
    Win32::{Foundation::S_OK, Media::Audio::*, System::Com::*},
    core::*,
};

const SYSTEM: &str = "system";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Channel {
    pub id: String,
    /// Порожня для системних звуків.
    pub name: String,
    pub level: u8,
}

struct Session {
    id: String,
    volume: ISimpleAudioVolume,
}

fn sessions() -> Result<Vec<Session>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let manager: IAudioSessionManager2 = devices.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        let mut out = Vec::new();
        for i in 0..list.GetCount()? {
            let Ok(session) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if session.GetState().is_ok_and(|s| s == AudioSessionStateExpired) {
                continue;
            }
            let id = if session.IsSystemSoundsSession() == S_OK {
                Some(SYSTEM.to_string())
            } else {
                session.GetProcessId().ok().and_then(process_path)
            };
            let (Some(id), Ok(volume)) = (id, session.cast()) else { continue };
            out.push(Session { id, volume });
        }
        Ok(out)
    }
}

fn name(id: &str) -> String {
    static NAMES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    if id == SYSTEM {
        return String::new();
    }
    if let Some(n) = NAMES.lock().unwrap().get_or_insert_default().get(id) {
        return n.clone();
    }
    let name = tasks::describe(id).0;
    NAMES.lock().unwrap().get_or_insert_default().insert(id.into(), name.clone());
    name
}

/// Одна програма може мати кілька сеансів, показуємо найгучніший.
pub fn channels() -> Vec<Channel> {
    let mut out: Vec<Channel> = Vec::new();
    for s in sessions().unwrap_or_default() {
        let muted = unsafe { s.volume.GetMute() }.is_ok_and(|m| m.as_bool());
        let level = if muted { 0 } else { (unsafe { s.volume.GetMasterVolume() }.unwrap_or(0.0) * 100.0).round() as u8 };
        match out.iter_mut().find(|c| c.id == s.id) {
            Some(c) => c.level = c.level.max(level),
            None => out.push(Channel { name: name(&s.id), id: s.id, level }),
        }
    }
    out.sort_by_key(|c| (c.id == SYSTEM, c.name.to_lowercase()));
    out
}

pub fn set(id: &str, level: u8) -> Result<()> {
    for s in sessions()?.iter().filter(|s| s.id == id) {
        unsafe {
            s.volume.SetMasterVolume(level.min(100) as f32 / 100.0, std::ptr::null())?;
            s.volume.SetMute(false, std::ptr::null())?;
        }
    }
    Ok(())
}
