//! Гучність програми, де грає музика. Стан читається на вимогу, доки його видно.

use crate::{
    tasks::{self, packaged_id},
    util::process_path,
};
use serde::Serialize;
use std::sync::Mutex;
use windows::{
    Win32::{Media::Audio::*, System::Com::*},
    core::*,
};

/// Програма з плеєром: ідентифікатор від системи й файл процесу, якому належить її вікно.
/// Вебпрограма браузера має власний ідентифікатор, а звук її йде від самого браузера.
pub struct Player {
    pub id: String,
    pub path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Channel {
    pub name: String,
    pub level: u8,
}

/// Програма може мати кілька сеансів.
fn sessions(player: &Player) -> Result<Vec<(String, ISimpleAudioVolume)>> {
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
            let Ok(pid) = session.GetProcessId() else { continue };
            let (Some(path), Ok(volume)) = (process_path(pid), session.cast()) else { continue };
            if belongs(player, &path) || packaged_id(pid).is_some_and(|id| id == player.id) {
                out.push((path, volume));
            }
        }
        Ok(out)
    }
}

fn belongs(player: &Player, path: &str) -> bool {
    player.path.as_ref().is_some_and(|p| p.eq_ignore_ascii_case(path)) || path.rsplit('\\').next().is_some_and(|file| file.eq_ignore_ascii_case(&player.id))
}

fn name(path: &str) -> String {
    static LAST: Mutex<(String, String)> = Mutex::new((String::new(), String::new()));
    let mut last = LAST.lock().unwrap();
    if last.0 != path {
        *last = (path.into(), tasks::describe(path).0);
    }
    last.1.clone()
}

/// Рівень найгучнішого сеансу. `None`, якщо програма зараз не має звуку.
pub fn read(player: &Player) -> Option<Channel> {
    let sessions = sessions(player).ok()?;
    let level = |v: &ISimpleAudioVolume| unsafe {
        if v.GetMute().is_ok_and(|m| m.as_bool()) { 0.0 } else { v.GetMasterVolume().unwrap_or(0.0) }
    };
    let loudest = sessions.iter().map(|(_, v)| level(v)).reduce(f32::max)?;
    Some(Channel { name: name(&sessions[0].0), level: (loudest * 100.0).round() as u8 })
}

pub fn set(player: &Player, level: u8) -> Result<()> {
    for (_, volume) in sessions(player)? {
        unsafe {
            volume.SetMasterVolume(level.min(100) as f32 / 100.0, std::ptr::null())?;
            volume.SetMute(false, std::ptr::null())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_belongs_to_the_player() {
        let chrome = r"C:\Chrome\chrome.exe";
        let web = Player { id: "Chrome._crx_abc".into(), path: Some(r"c:\chrome\Chrome.exe".into()) };
        assert!(belongs(&web, chrome));
        assert!(!belongs(&web, r"C:\Slack\slack.exe"));
        let hidden = Player { id: "Spotify.exe".into(), path: None };
        assert!(belongs(&hidden, r"C:\Apps\spotify.exe"));
        assert!(!belongs(&hidden, r"C:\Apps\notspotify.exe"));
    }
}
