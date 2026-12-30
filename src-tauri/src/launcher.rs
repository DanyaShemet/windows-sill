//! Встановлені програми, недавні файли, запуск і живлення. Оболонка Windows вимагає COM, тому все в одному потоці.

use crate::{
    icons,
    tasks::take_foreground_right,
    util::{log, text},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    env, fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, mpsc},
    thread,
    time::UNIX_EPOCH,
};
use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_TargetParsingPath},
        System::{Com::*, Power::SetSuspendState, Shutdown::LockWorkStation, Threading::CREATE_NO_WINDOW},
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::*,
};

const RECENT: usize = 6;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Entry {
    /// Назва в `shell:AppsFolder`, та сама, що AppUserModelID вікон програми.
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    /// Шлях до програми: за ним упізнаємо вікна без AppUserModelID.
    pub target: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RecentFile {
    pub path: String,
    pub name: String,
    pub icon: Option<String>,
    /// Секунди від 1970 року.
    pub used: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Catalog {
    pub apps: Vec<Entry>,
    pub recent: Vec<RecentFile>,
    pub user: String,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Power {
    Lock,
    Sleep,
    Restart,
    Shutdown,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    Display,
    Sound,
    Mixer,
    Network,
    Wifi,
    Bluetooth,
    Troubleshoot,
    All,
}

enum Request {
    Refresh,
    Open(String),
}

static REQUESTS: Mutex<Option<mpsc::Sender<Request>>> = Mutex::new(None);

fn request(r: Request) {
    if let Some(s) = REQUESTS.lock().unwrap().as_ref() {
        let _ = s.send(r);
    }
}

pub fn start(listener: impl Fn(Catalog) + Send + 'static) {
    let (send, receive) = mpsc::channel();
    *REQUESTS.lock().unwrap() = Some(send);
    request(Request::Refresh);
    thread::spawn(move || {
        if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
            return;
        }
        let mut icons = HashMap::new();
        for r in receive {
            match r {
                Request::Refresh => listener(Catalog {
                    apps: installed(&mut icons).inspect_err(|e| log(format!("installed apps are not available: {e}"))).unwrap_or_default(),
                    recent: recent(),
                    user: user(),
                }),
                Request::Open(what) => open(&what),
            }
        }
    });
}

pub fn refresh() {
    request(Request::Refresh);
}

pub fn launch(id: &str) {
    request(Request::Open(format!("shell:AppsFolder\\{id}")));
}

pub fn open_file(path: String) {
    request(Request::Open(path));
}

pub fn open_settings(page: Page) {
    request(Request::Open(
        match page {
            Page::Display => "ms-settings:display",
            Page::Sound => "ms-settings:sound",
            Page::Mixer => "ms-settings:apps-volume",
            Page::Network => "ms-settings:network",
            Page::Troubleshoot => "ms-settings:troubleshoot",
            Page::Wifi => "ms-settings:network-wifi",
            Page::Bluetooth => "ms-settings:bluetooth",
            Page::All => "ms-settings:",
        }
        .into(),
    ));
}

fn open(what: &str) {
    take_foreground_right();
    // Понад 32 означає успіх.
    let result = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) }.0 as usize;
    if result <= 32 {
        log(format!("nothing was opened, error {result}"));
    }
}

pub fn power(action: Power) {
    let shutdown = |how: &str| {
        // Без /f: програма з незбереженим файлом може зупинити вимкнення, як і у звичайній Windows.
        if let Err(e) = Command::new("shutdown.exe").args([how, "/t", "0"]).creation_flags(CREATE_NO_WINDOW.0).spawn() {
            log(format!("shutdown did not start: {e}"));
        }
    };
    match action {
        Power::Lock => unsafe {
            let _ = LockWorkStation();
        },
        Power::Sleep => unsafe {
            SetSuspendState(0, 0, 0);
        },
        Power::Restart => shutdown("/r"),
        Power::Shutdown => shutdown("/s"),
    }
}

// ---------- програми ----------

fn property(item: &IShellItem, key: &PROPERTYKEY) -> String {
    unsafe { item.cast::<IShellItem2>().and_then(|i| i.GetString(key)) }.map(text).unwrap_or_default()
}

fn installed(icons: &mut HashMap<String, Option<String>>) -> Result<Vec<Entry>> {
    let mut out = Vec::new();
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DONT_VERIFY, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut next = [None];
            let mut n = 0;
            if items.Next(&mut next, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let [Some(item)] = next else { break };
            let (Ok(id), Ok(name)) = (item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING), item.GetDisplayName(SIGDN_NORMALDISPLAY)) else { continue };
            let id = text(id);
            let icon = icons.entry(id.clone()).or_insert_with(|| icons::from_item(&item)).clone();
            out.push(Entry { name: text(name), icon, target: property(&item, &PKEY_Link_TargetParsingPath), id });
        }
    }
    out.sort_by_key(|e| e.name.to_lowercase());
    Ok(out)
}

fn find<'a>(apps: &'a [Entry], id: &str, target: &str) -> Option<&'a Entry> {
    apps.iter()
        .find(|a| !id.is_empty() && a.id == id)
        .or_else(|| apps.iter().find(|a| !target.is_empty() && a.target.eq_ignore_ascii_case(target)))
}

fn app_data(folder: &str) -> PathBuf {
    PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join(folder)
}

fn shortcuts(folder: &Path) -> Vec<PathBuf> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path());
    files.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))).collect()
}

/// Програми, закріплені на рідній панелі завдань. Викликати з потоку, де працює `start`.
pub fn taskbar_pins(apps: &[Entry]) -> Vec<String> {
    let mut links = shortcuts(&app_data("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar"));
    links.sort();
    let mut out: Vec<String> = Vec::new();
    for link in links {
        let Some(item) = icons::shell_item(&link.to_string_lossy()) else { continue };
        let found = find(apps, &property(&item, &PKEY_AppUserModel_ID), &property(&item, &PKEY_Link_TargetParsingPath));
        // Ярлик Провідника не має ні того, ні іншого, збігається лише назва.
        let found = found.or_else(|| apps.iter().find(|a| link.file_stem().is_some_and(|s| s.to_string_lossy() == a.name)));
        match found {
            Some(a) if !out.contains(&a.id) => out.push(a.id.clone()),
            Some(_) => {}
            None => log(format!("taskbar shortcut has no installed app: {}", link.display())),
        }
    }
    out
}

/// Ім'я людини, яким Windows підписує її файли. Сама тека профілю має лише ім'я входу. Без нього беремо `USERNAME`.
fn user() -> String {
    let name = unsafe { SHGetKnownFolderItem::<IShellItem>(&FOLDERID_UsersFiles, KF_FLAG_DEFAULT, None).and_then(|i| i.GetDisplayName(SIGDN_NORMALDISPLAY)) };
    name.map(text).ok().filter(|n| !n.is_empty()).unwrap_or_else(|| env::var("USERNAME").unwrap_or_default())
}

fn recent() -> Vec<RecentFile> {
    let mut links: Vec<(u64, PathBuf)> = shortcuts(&app_data("Microsoft\\Windows\\Recent"))
        .into_iter()
        .filter_map(|p| Some((fs::metadata(&p).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs(), p)))
        .collect();
    links.sort_by_key(|(used, _)| std::cmp::Reverse(*used));
    let mut out: Vec<RecentFile> = Vec::new();
    for (used, link) in links {
        let Some(item) = icons::shell_item(&link.to_string_lossy()) else { continue };
        let path = property(&item, &PKEY_Link_TargetParsingPath);
        // Мережеві шляхи не перевіряємо: недоступний сервер затримав би все меню.
        if path.is_empty() || path.starts_with("\\\\") || out.iter().any(|r| r.path == path) || !Path::new(&path).exists() {
            continue;
        }
        let name = Path::new(&path).file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
        out.push(RecentFile { icon: icons::shell_item(&path).and_then(|i| icons::from_item(&i)), name, path, used });
        if out.len() == RECENT {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, target: &str) -> Entry {
        Entry { id: id.into(), name: id.into(), icon: None, target: target.into() }
    }

    #[test]
    fn user_has_a_name() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        assert!(!user().is_empty());
    }

    #[test]
    fn shortcut_is_matched_by_id_then_by_path() {
        let apps = [entry("Chrome", "C:\\chrome.exe"), entry("Chrome.App", "C:\\chrome.exe"), entry("Tool", "D:\\Tool.exe")];
        assert_eq!(find(&apps, "Chrome.App", "C:\\chrome.exe").unwrap().id, "Chrome.App");
        assert_eq!(find(&apps, "", "d:\\tool.EXE").unwrap().id, "Tool");
        assert!(find(&apps, "", "").is_none());
    }
}
