//! Шпалери: живі малює Wallpaper Engine за нашими командами, звичайні картинки ставить сама Windows.

use crate::{
    bars::monitors,
    icons,
    system::is_running,
    util::{data_dir, log, text},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        System::{Com::*, Registry::*, Threading::CREATE_NO_WINDOW},
        UI::{
            Shell::{Common::COMDLG_FILTERSPEC, *},
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

/// Картинки готових тем лежать усередині програми, а Windows потрібен файл.
const BUILT_IN: [(&str, &[u8]); 5] = [
    ("day.jpg", include_bytes!("../wallpapers/day.jpg")),
    ("night.jpg", include_bytes!("../wallpapers/night.jpg")),
    ("harbour.jpg", include_bytes!("../wallpapers/harbour.jpg")),
    ("kelp.jpg", include_bytes!("../wallpapers/kelp.jpg")),
    ("chalk.jpg", include_bytes!("../wallpapers/chalk.jpg")),
];

/// `file`: `project.json` живої шпалери, шлях до картинки або назва вбудованої.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "kind", content = "file")]
pub enum Wallpaper {
    Live(String),
    Picture(String),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Live {
    pub file: String,
    pub title: String,
    /// `scene`, `video`, `web` або `application`.
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Library {
    pub installed: bool,
    pub running: bool,
    pub paused: bool,
    pub muted: bool,
    pub items: Vec<Live>,
    pub current: Wallpaper,
    /// Картинка Windows до першої зміни із Sill.
    pub original: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Control {
    Open,
    Pause,
    /// Вивантажує шпалеру з пам'яті й відеокарти, `Play` повертає її.
    Stop,
    Play,
    Mute,
    Unmute,
}

/// Wallpaper Engine не повідомляє цього, тож пам'ятаємо власні команди.
static PAUSED: AtomicBool = AtomicBool::new(false);
static MUTED: AtomicBool = AtomicBool::new(false);
static STOPPED: AtomicBool = AtomicBool::new(false);

// ---------- Wallpaper Engine ----------

fn engine() -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    let mut size = size_of_val(&path) as u32;
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\WallpaperEngine"), w!("installPath"), RRF_RT_REG_SZ, None, Some(path.as_mut_ptr() as *mut _), Some(&mut size)) };
    let path = PathBuf::from(String::from_utf16_lossy(&path[..(size as usize / 2).saturating_sub(1)]));
    (found.is_ok() && path.is_file()).then_some(path)
}

fn active(engine: &Path) -> bool {
    ["wallpaper64.exe", "wallpaper32.exe"].iter().any(|name| is_running(&engine.with_file_name(name).to_string_lossy()))
}

/// Чи є на столі жива шпалера: після закриття вона лишається в налаштуваннях Wallpaper Engine.
fn drawing() -> bool {
    extern "system" fn check(h: HWND, found: LPARAM) -> BOOL {
        let mut class = [0u16; 32];
        unsafe {
            let n = GetClassNameW(h, &mut class) as usize;
            let live = String::from_utf16_lossy(&class[..n]).starts_with("WPEDesktop") && IsWindowVisible(h).as_bool();
            if live {
                *(found.0 as *mut bool) = true;
            }
            (!live).into()
        }
    }
    let mut found = false;
    unsafe {
        let _ = EnumChildWindows(Some(GetDesktopWindow()), Some(check), LPARAM(&raw mut found as isize));
    }
    found
}

fn command(args: &[&str]) -> std::result::Result<(), String> {
    let engine = engine().ok_or("Wallpaper Engine is not installed")?;
    Command::new(engine).arg("-control").args(args).creation_flags(CREATE_NO_WINDOW.0).status().map(drop).map_err(|e| e.to_string())
}

pub fn control(control: Control) -> std::result::Result<(), String> {
    match control {
        Control::Open => {
            let engine = engine().ok_or("Wallpaper Engine is not installed")?;
            Command::new(engine).spawn().map(drop).map_err(|e| e.to_string())
        }
        Control::Pause | Control::Stop | Control::Play => {
            command(&[match control {
                Control::Pause => "pause",
                Control::Stop => "stop",
                _ => "play",
            }])?;
            PAUSED.store(matches!(control, Control::Pause), Ordering::Relaxed);
            STOPPED.store(matches!(control, Control::Stop), Ordering::Relaxed);
            Ok(())
        }
        Control::Mute | Control::Unmute => {
            command(&[if matches!(control, Control::Mute) { "mute" } else { "unmute" }])?;
            MUTED.store(matches!(control, Control::Mute), Ordering::Relaxed);
            Ok(())
        }
    }
}

/// Чи зупинена жива шпалера. `None`: Wallpaper Engine не працює.
pub fn stopped() -> Option<bool> {
    engine().is_some_and(|e| active(&e)).then(|| STOPPED.load(Ordering::Relaxed))
}

fn project(file: &Path) -> Option<serde_json::Value> {
    let text = fs::read_to_string(file).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Майстерня Steam лежить у тій самій бібліотеці, що й сама програма, а власні шпалери в її теці.
fn folders(engine: &Path) -> Vec<PathBuf> {
    let Some(root) = engine.parent() else { return Vec::new() };
    let mut out = vec![root.join("projects/myprojects"), root.join("projects/defaultprojects")];
    if let Some(steam) = root.ancestors().nth(2) {
        out.insert(0, steam.join("workshop/content/431960"));
    }
    out
}

fn items(engine: &Path) -> Vec<Live> {
    let mut out: Vec<Live> = folders(engine)
        .iter()
        .flat_map(|f| fs::read_dir(f).into_iter().flatten().flatten())
        .filter_map(|dir| {
            let file = dir.path().join("project.json");
            let json = project(&file)?;
            let field = |name: &str| json[name].as_str().unwrap_or_default().to_string();
            // Пресет чужої шпалери типу не має.
            let kind = field("type").to_lowercase();
            let title = field("title");
            (!title.is_empty() && !kind.is_empty()).then(|| Live { file: slashes(&file.to_string_lossy()), title, kind })
        })
        .collect();
    out.sort_by_key(|i| i.title.to_lowercase());
    out
}

fn slashes(path: &str) -> String {
    path.replace('/', "\\")
}

/// Шпалера першого монітора з налаштувань Wallpaper Engine: команда `getWallpaper` повертає порожній рядок.
fn current_live(config: &serde_json::Value, user: &str) -> Option<String> {
    let users = config.as_object()?;
    let general = users.get(user).or_else(|| users.values().find(|v| v["general"].is_object()))?;
    let screens = general["general"]["wallpaperconfig"]["selectedwallpapers"].as_object()?;
    let file = screens.get("Monitor0").or_else(|| screens.values().next())?["file"].as_str()?;
    let folder = Path::new(file).parent()?;
    Some(slashes(&folder.join("project.json").to_string_lossy()))
}

// ---------- картинки ----------

fn original_file() -> PathBuf {
    data_dir().join("original-wallpaper.txt")
}

fn windows_picture() -> Option<String> {
    let mut path = [0u16; 1024];
    unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, Some(path.as_mut_ptr() as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).ok()? };
    let path = String::from_utf16_lossy(&path).trim_end_matches('\0').to_string();
    (!path.is_empty()).then_some(path)
}

/// Повний шлях; вбудовану картинку за потреби записує на диск.
fn resolve(file: &str) -> Option<PathBuf> {
    let Some((name, bytes)) = BUILT_IN.iter().find(|(name, _)| *name == file) else {
        let path = PathBuf::from(file);
        return path.is_absolute().then_some(path);
    };
    let dir = data_dir().join("wallpapers");
    let path = dir.join(name);
    if fs::metadata(&path).map_or(0, |m| m.len()) != bytes.len() as u64 {
        fs::create_dir_all(&dir).and_then(|_| fs::write(&path, bytes)).inspect_err(|e| log(format!("wallpaper {name}: {e}"))).ok()?;
    }
    Some(path)
}

fn set_picture(file: &str) -> std::result::Result<(), String> {
    let path = resolve(file).filter(|p| p.is_file()).ok_or("The picture is gone")?;
    if !original_file().exists() && let Some(before) = windows_picture() {
        fs::write(original_file(), before).map_err(|e| e.to_string())?;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let desktop: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        desktop.SetWallpaper(None, &HSTRING::from(path.as_path())).map_err(|e| e.to_string())?;
        let _ = desktop.SetPosition(DWPOS_FILL);
    }
    // Жива шпалера закривала б картинку.
    if engine().is_some_and(|e| active(&e)) { command(&["closeWallpaper"]) } else { Ok(()) }
}

/// Вікно вибору файлу потребує однопотокового COM, тому має власний потік.
pub fn pick(owner: Option<isize>) -> Option<String> {
    thread::spawn(move || unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let pictures = [COMDLG_FILTERSPEC { pszName: w!("Pictures"), pszSpec: w!("*.jpg;*.jpeg;*.png;*.bmp;*.webp;*.heic") }];
        dialog.SetFileTypes(&pictures).ok()?;
        dialog.Show(owner.map(|h| HWND(h as *mut _))).ok()?;
        dialog.GetResult().and_then(|i| i.GetDisplayName(SIGDN_FILESYSPATH)).ok().map(text)
    })
    .join()
    .ok()
    .flatten()
}

/// Під час видалення: картинка з набору Sill зникне разом із ним, тому повертаємо попередню.
/// Картинку, яку людина вибрала сама, не чіпаємо.
pub fn give_back(own: Option<Wallpaper>) {
    let ours = data_dir().join("wallpapers");
    if windows_picture().is_some_and(|p| Path::new(&p).starts_with(&ours)) {
        let live = Some(library().current).filter(|w| matches!(w, Wallpaper::Live(_))).or(own.filter(|w| matches!(w, Wallpaper::Live(_))));
        let before = fs::read_to_string(original_file()).ok().filter(|p| Path::new(p).is_file());
        let windows = std::env::var("SystemRoot").unwrap_or_default() + r"\Web\Wallpaper\Windows\img0.jpg";
        if let Err(e) = set_picture(&before.unwrap_or(windows)) {
            log(format!("the previous picture did not return: {e}"));
            return;
        }
        if let Some(live) = live {
            let _ = set(&live);
        }
    }
    let _ = fs::remove_dir_all(ours);
    for file in [original_file(), data_dir().join("sill.log")] {
        let _ = fs::remove_file(file);
    }
}

// ---------- спільне ----------

pub fn library() -> Library {
    let engine = engine();
    let running = engine.as_ref().is_some_and(|e| active(e));
    let live = engine.as_ref().filter(|_| running && drawing()).and_then(|e| {
        let config = project(&e.with_file_name("config.json"))?;
        current_live(&config, &std::env::var("USERNAME").unwrap_or_default())
    });
    let picture = windows_picture().unwrap_or_default();
    let built_in = BUILT_IN.iter().find(|(name, _)| data_dir().join("wallpapers").join(name).as_os_str().eq_ignore_ascii_case(&picture));
    Library {
        installed: engine.is_some(),
        running,
        paused: running && PAUSED.load(Ordering::Relaxed),
        muted: running && MUTED.load(Ordering::Relaxed),
        items: engine.map(|e| items(&e)).unwrap_or_default(),
        current: live.map_or_else(|| Wallpaper::Picture(built_in.map_or(picture, |(name, _)| name.to_string())), Wallpaper::Live),
        original: fs::read_to_string(original_file()).ok(),
    }
}

pub fn set(wallpaper: &Wallpaper) -> std::result::Result<(), String> {
    match wallpaper {
        Wallpaper::Picture(file) => set_picture(file),
        Wallpaper::Live(file) => {
            if !Path::new(file).is_file() {
                return Err("The wallpaper is gone".into());
            }
            if !engine().is_some_and(|e| active(&e)) {
                return Err("Wallpaper Engine is not running".into());
            }
            for i in 0..monitors().len() {
                command(&["openWallpaper", "-file", file, "-monitor", &i.to_string()])?;
            }
            Ok(())
        }
    }
}

/// Файл, з якого видно, як виглядає шпалера.
fn preview_file(file: &str) -> Option<PathBuf> {
    let path = resolve(file)?;
    if path.file_name()? != "project.json" {
        return Some(path);
    }
    Some(path.with_file_name(project(&path)?["preview"].as_str()?))
}

/// Нерухоме зменшене зображення, для GIF перший кадр.
pub fn thumbnail(file: &str, size: i32) -> Option<Vec<u8>> {
    let (w, h, rgba) = pixels(file, size)?;
    icons::encode(w, h, &rgba)
}

fn pixels(file: &str, size: i32) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let item = icons::shell_item(&preview_file(file)?.to_string_lossy())?;
    icons::pixels(&item, size, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK)
}

/// До п'яти кольорів шпалери, перший найкраще підходить для акценту.
pub fn colours(file: &str) -> Vec<String> {
    pixels(file, 256).map(|(_, _, rgba)| palette(&rgba)).unwrap_or_default()
}

fn palette(rgba: &[u8]) -> Vec<String> {
    let mut buckets = vec![[0u32; 4]; 4096];
    for p in rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 128) {
        let b = &mut buckets[(p[0] as usize >> 4) << 8 | (p[1] as usize >> 4) << 4 | p[2] as usize >> 4];
        for i in 0..3 {
            b[i] += p[i] as u32;
        }
        b[3] += 1;
    }
    let mut found: Vec<([i32; 3], f32)> = buckets
        .iter()
        .filter(|b| b[3] > 0)
        .map(|b| {
            let c = [b[0], b[1], b[2]].map(|v| (v / b[3]) as i32);
            let vivid = (c.iter().max().unwrap() - c.iter().min().unwrap()) as f32 / 255.0;
            // Невелика яскрава пляма важливіша за велике сіре чи майже чорне тло.
            (c, (b[3] as f32).sqrt() * (0.01 + vivid * vivid))
        })
        .collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut out: Vec<[i32; 3]> = Vec::new();
    for (c, _) in found {
        let far = |o: &[i32; 3]| (0..3).map(|i| (o[i] - c[i]).pow(2)).sum::<i32>() > 60 * 60;
        if out.len() < 5 && out.iter().all(far) {
            out.push(c);
        }
    }
    out.iter().map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vivid_spot_beats_grey_background() {
        let mut picture = [90u8, 90, 90, 255].repeat(900);
        picture.extend([230u8, 110, 70, 255].repeat(100));
        assert_eq!(palette(&picture), ["#e66e46", "#5a5a5a"]);
        let mut night = [8u8, 8, 22, 255].repeat(9000);
        night.extend([150u8, 60, 190, 255].repeat(300));
        assert_eq!(palette(&night)[0], "#963cbe");
        assert!(palette(&[]).is_empty());
    }

    #[test]
    fn current_wallpaper_from_config() {
        let config = serde_json::json!({
            "?installdirectory": "C:/x",
            "Ann": { "general": { "wallpaperconfig": { "selectedwallpapers": { "Monitor0": { "file": "C:/lib/42/scene.pkg" } } } } }
        });
        assert_eq!(current_live(&config, "Ann").as_deref(), Some(r"C:\lib\42\project.json"));
        assert_eq!(current_live(&config, "Bob").as_deref(), Some(r"C:\lib\42\project.json"));
        assert_eq!(current_live(&serde_json::json!({}), "Ann"), None);
    }

    #[test]
    fn library_sits_next_to_the_engine() {
        let found = folders(Path::new(r"D:\Steam\steamapps\common\wallpaper_engine\wallpaper64.exe"));
        assert_eq!(found[0], Path::new(r"D:\Steam\steamapps\workshop\content\431960"));
    }
}
