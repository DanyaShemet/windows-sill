//! Встановлені програми, недавні файли, запуск і живлення. Оболонка Windows вимагає COM, тому все в одному потоці.

use crate::{
    icons,
    tasks::take_foreground_right,
    util::{data_dir, log, text, write_atomic},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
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
        // Список із минулого разу: збирати іконки всіх програм довго, а док чекає на свої.
        let mut saved = fs::read(cache()).unwrap_or_default();
        if let Some(apps) = from_cache(&saved) {
            listener(Catalog { apps, recent: Vec::new(), user: user() });
        }
        let mut icons = HashMap::new();
        for r in receive {
            match r {
                Request::Refresh => {
                    let apps = installed(&mut icons).inspect_err(|e| log(format!("installed apps are not available: {e}"))).unwrap_or_default();
                    let next = to_cache(&apps);
                    if !apps.is_empty() && next != saved {
                        if let Err(e) = write_atomic(&cache(), &next) {
                            log(format!("list of apps was not saved: {e}"));
                        }
                        saved = next;
                    }
                    listener(Catalog { apps, recent: recent(), user: user() });
                }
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

fn each_app(mut f: impl FnMut(String, IShellItem)) -> Result<()> {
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
            if let Ok(id) = item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING) {
                f(text(id), item);
            }
        }
    }
    Ok(())
}

fn installed(icons: &mut HashMap<String, Option<String>>) -> Result<Vec<Entry>> {
    let mut out = Vec::new();
    each_app(|id, item| {
        if let Ok(name) = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) } {
            out.push(Entry { name: text(name), icon: None, target: property(&item, &PKEY_Link_TargetParsingPath), id });
        }
    })?;
    let new: HashSet<String> = out.iter().filter(|e| !icons.contains_key(&e.id)).map(|e| e.id.clone()).collect();
    if !new.is_empty() {
        match icons_from_helper(&new) {
            Ok(found) => icons.extend(found),
            Err(e) => {
                log(format!("icon helper did not work: {e}"));
                each_app(|id, item| {
                    if new.contains(&id) {
                        icons.insert(id, icons::from_item(&item));
                    }
                })?;
            }
        }
        // Програму без іконки вдруге не питаємо.
        for id in new {
            icons.entry(id).or_default();
        }
    }
    for e in &mut out {
        e.icon = icons.get(&e.id).cloned().flatten();
    }
    out.sort_by_key(|e| e.name.to_lowercase());
    Ok(out)
}

// ---------- список із минулого разу ----------

/// Змінити разом із форматом файлу.
const CACHE_VERSION: &[u8] = b"sill apps 1";

fn cache() -> PathBuf {
    data_dir().join("apps.bin")
}

/// Під час видалення Sill.
pub fn forget() {
    let _ = fs::remove_file(cache());
}

fn to_cache(apps: &[Entry]) -> Vec<u8> {
    let mut out = Vec::new();
    pack(&mut out, CACHE_VERSION);
    for a in apps {
        let icon = a.icon.as_deref().unwrap_or_default();
        for part in [a.id.as_bytes(), a.name.as_bytes(), a.target.as_bytes(), icon.as_bytes(), &icons::png(icon).unwrap_or_default()] {
            pack(&mut out, part);
        }
    }
    out
}

fn from_cache(bytes: &[u8]) -> Option<Vec<Entry>> {
    let parts = unpack(bytes)?;
    let (version, parts) = parts.split_first()?;
    let (apps, rest) = parts.as_chunks::<5>();
    if *version != CACHE_VERSION || !rest.is_empty() {
        return None;
    }
    let string = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let entry = |[id, name, target, icon, png]: &[&[u8]; 5]| {
        let icon = (!png.is_empty()).then(|| string(icon));
        if let Some(icon) = &icon {
            icons::keep(icon.clone(), png.to_vec());
        }
        Entry { id: string(id), name: string(name), icon, target: string(target) }
    };
    Some(apps.iter().map(entry).collect())
}

// ---------- іконки в окремому процесі ----------

pub const ICONS: &str = "--icons";

/// Windows назавжди лишає у процесі копію кожної великої іконки: 250 програм займали б 50 МБ замість 2.
/// Тому іконки дістає копія Sill, яка одразу закривається.
fn icons_from_helper(ids: &HashSet<String>) -> std::io::Result<HashMap<String, Option<String>>> {
    let mut helper = Command::new(env::current_exe()?).arg(ICONS).stdin(Stdio::piped()).stdout(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0).spawn()?;
    let list = ids.iter().map(String::as_str).collect::<Vec<_>>().join("\n");
    // Спершу весь список, потім відповідь: помічник пише, лише коли дочитав.
    let sent = helper.stdin.take().map_or(Ok(()), |mut i| i.write_all(list.as_bytes()));
    let mut answer = Vec::new();
    let read = helper.stdout.take().map_or(Ok(0), |mut o| o.read_to_end(&mut answer));
    let status = helper.wait()?;
    sent?;
    read?;
    if !status.success() {
        return Err(std::io::Error::other(format!("{status}")));
    }
    let parts = unpack(&answer).ok_or_else(|| std::io::Error::other("the answer is cut"))?;
    let mut out = HashMap::new();
    for [app, icon, png] in parts.as_chunks::<3>().0 {
        let icon = String::from_utf8_lossy(icon).into_owned();
        icons::keep(icon.clone(), png.to_vec());
        out.insert(String::from_utf8_lossy(app).into_owned(), Some(icon));
    }
    Ok(out)
}

/// Тіло помічника: читає назви програм, пише трійки «програма, назва іконки, PNG».
pub fn send_icons() {
    let mut list = String::new();
    let _ = std::io::stdin().read_to_string(&mut list);
    let wanted: HashSet<&str> = list.lines().collect();
    let mut out = Vec::new();
    let found = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok().and_then(|()| {
        each_app(|id, item| {
            if wanted.contains(id.as_str()) && let Some(icon) = icons::from_item(&item) && let Some(png) = icons::png(&icon) {
                for part in [id.as_bytes(), icon.as_bytes(), &png] {
                    pack(&mut out, part);
                }
            }
        })
    });
    if found.is_err() || std::io::stdout().write_all(&out).is_err() {
        std::process::exit(1);
    }
}

/// Довжина, далі вміст.
fn pack(out: &mut Vec<u8>, part: &[u8]) {
    out.extend((part.len() as u32).to_le_bytes());
    out.extend(part);
}

fn unpack(mut bytes: &[u8]) -> Option<Vec<&[u8]>> {
    let mut out = Vec::new();
    while !bytes.is_empty() {
        let (length, rest) = bytes.split_first_chunk::<4>()?;
        let (part, rest) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
        out.push(part);
        bytes = rest;
    }
    Some(out)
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
    fn packed_parts_come_back() {
        let mut bytes = Vec::new();
        for part in [&b"app"[..], b"", b"png"] {
            pack(&mut bytes, part);
        }
        assert_eq!(unpack(&bytes).unwrap(), [&b"app"[..], b"", b"png"]);
        assert!(unpack(&bytes[..bytes.len() - 1]).is_none());
    }

    #[test]
    fn list_of_apps_survives_a_restart() {
        icons::keep("test-icon".into(), b"png".to_vec());
        let apps = [Entry { icon: Some("test-icon".into()), ..entry("A", "C:\\a.exe") }, entry("Б", "")];
        let bytes = to_cache(&apps);
        assert_eq!(from_cache(&bytes).unwrap(), apps);
        assert!(from_cache(&bytes[..bytes.len() - 1]).is_none());
        assert!(from_cache(b"").is_none());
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
