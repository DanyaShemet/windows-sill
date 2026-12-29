//! Оновлення з релізів GitHub. Мережа лише з дозволу: доки перемикач вимкнено, запитів немає.
//! Файл приймається тільки з підписом нашого ключа.

use crate::{app::updates_allowed, guard, util::log};
use serde::Serialize;
use std::{
    sync::{Mutex, mpsc},
    thread,
    time::Duration,
};
use tauri::{AppHandle, Emitter, async_runtime::block_on};
use tauri_plugin_updater::{Update, UpdaterExt};
use windows::Win32::{
    System::SystemInformation::GetTickCount,
    UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const RETRY: Duration = Duration::from_secs(30 * 60);
const LOOK: Duration = Duration::from_secs(30);
/// Під час встановлення панелі на кілька секунд зникають, тож чекаємо, доки людина відійде.
const AWAY: u32 = 5 * 60 * 1000;

#[derive(Clone, Debug, Default, Serialize)]
pub struct State {
    pub version: String,
    /// Завантажена версія, яка чекає на встановлення.
    pub ready: Option<String>,
}

pub enum Request {
    Check,
    Install,
}

static REQUESTS: Mutex<Option<mpsc::Sender<Request>>> = Mutex::new(None);
static READY: Mutex<Option<String>> = Mutex::new(None);

pub fn request(r: Request) {
    if let Some(s) = REQUESTS.lock().unwrap().as_ref() {
        let _ = s.send(r);
    }
}

pub fn state(app: &AppHandle) -> State {
    State { version: app.package_info().version.to_string(), ready: READY.lock().unwrap().clone() }
}

fn announce(app: &AppHandle, ready: Option<String>) {
    *READY.lock().unwrap() = ready;
    let _ = app.emit("update", state(app));
}

fn away() -> bool {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { GetLastInputInfo(&mut last).as_bool() && GetTickCount().wrapping_sub(last.dwTime) > AWAY }
}

async fn find(app: &AppHandle) -> tauri_plugin_updater::Result<Option<(Update, Vec<u8>)>> {
    // Модуль передав би новій версії аргументи цього процесу, тобто `--shell` зі старим номером сторожа.
    let updater = app.updater_builder().restart_after_install(false).installer_args(["/R", "/ARGS", guard::AUTOSTART]).build()?;
    let Some(update) = updater.check().await? else { return Ok(None) };
    let file = update.download(|_, _| {}, || {}).await?;
    Ok(Some((update, file)))
}

pub fn start(app: AppHandle) {
    let (send, receive) = mpsc::channel();
    let _ = send.send(Request::Check);
    *REQUESTS.lock().unwrap() = Some(send);
    thread::spawn(move || {
        let mut found: Option<(Update, Vec<u8>)> = None;
        let mut pause = DAY;
        loop {
            let request = receive.recv_timeout(if found.is_some() { LOOK } else { pause });
            if !updates_allowed(&app) {
                if found.take().is_some() {
                    announce(&app, None);
                }
                continue;
            }
            if let Some((update, file)) = &found {
                if matches!(request, Ok(Request::Install)) || request.is_err() && away() {
                    log(format!("installing version {}", update.version));
                    // Успішний виклик завершує процес, а сторож повертає Windows, доки працює інсталятор.
                    if let Err(e) = update.install(file) {
                        log(format!("update was not installed: {e}"));
                        found = None;
                        pause = DAY;
                        announce(&app, None);
                    }
                }
                continue;
            }
            match block_on(find(&app)) {
                Ok(next) => {
                    pause = DAY;
                    if let Some((update, _)) = &next {
                        announce(&app, Some(update.version.clone()));
                    }
                    found = next;
                }
                Err(e) => {
                    log(format!("no update check: {e}"));
                    pause = RETRY;
                }
            }
        }
    });
}
