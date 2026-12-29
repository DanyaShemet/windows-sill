use crate::{
    util::{log, write_atomic},
    wallpaper::Wallpaper,
};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum ClockFont {
    #[default]
    Onest,
    Literata,
    Unbounded,
}

/// Усе, що зберігає тема.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Look {
    pub appearance: Appearance,
    pub blur: bool,
    /// `#rrggbb`. `None`: власний колір світлої або темної теми.
    pub accent: Option<String>,
    pub clock_font: ClockFont,
    /// Прозорість панелей і віджетів, відсотки.
    pub transparency: u8,
    /// Заокруглення віджетів, пікселі.
    pub radius: u8,
    /// `None`, доки шпалер не вибрали в Sill.
    pub wallpaper: Option<Wallpaper>,
}

impl Default for Look {
    fn default() -> Self {
        Self { appearance: Appearance::System, blur: true, accent: None, clock_font: ClockFont::Onest, transparency: 34, radius: 26, wallpaper: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    #[serde(flatten)]
    pub look: Look,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    #[serde(flatten)]
    pub look: Look,
    /// Теми, які зберегла людина.
    pub themes: Vec<Theme>,
    /// Акцент змінюється разом зі шпалерою.
    pub accent_follows: bool,
    /// Остання шпалера, яка не з набору Sill: її повертає пресет «My wallpaper».
    pub own_wallpaper: Option<Wallpaper>,
    /// Дозвіл шукати й ставити нові версії. Без нього Sill не звертається до мережі.
    pub updates: bool,
    /// Без смуги немає трея й годинника, тому острів і док працюють лише разом із нею.
    /// Усе, що замінює звичний вигляд Windows: смуга, острів, док із «Пуском», панель іконок.
    pub panels: bool,
    /// Панель іконок не ховається.
    pub icons_open: bool,
    pub widgets: bool,
    /// Клік по віджету CPU чи пам'яті відкриває монітор ресурсів.
    pub monitor: bool,
    /// WSL, сесії Claude Code й MCP у моніторі ресурсів.
    pub developer: bool,
    /// `None`, доки стіл не змінювали: розкладку підбирає інтерфейс під розмір екрана.
    pub layout: Option<Vec<Widget>>,
    /// Програми, чиї іконки трея видно завжди.
    pub tray_shown: Vec<String>,
    /// Док завжди показує всі програми.
    pub dock_wide: bool,
    /// `None`, доки програми не взято з рідної панелі завдань.
    pub dock_pins: Option<Vec<String>>,
    pub start_groups: Vec<Group>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Clock,
    Music,
    Cpu,
    Memory,
    Battery,
    Developer,
}

/// Положення й розмір у клітинках сітки.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Widget {
    pub id: u32,
    pub kind: Kind,
    pub c: u32,
    pub r: u32,
    pub w: u32,
    pub h: u32,
    /// Прозорість, відсотки.
    pub alpha: u8,
    pub radius: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    pub apps: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            look: Look::default(),
            themes: Vec::new(),
            accent_follows: false,
            own_wallpaper: None,
            updates: false,
            panels: true,
            icons_open: false,
            widgets: true,
            monitor: true,
            developer: false,
            layout: None,
            tray_shown: Vec::new(),
            dock_wide: false,
            dock_pins: None,
            start_groups: Vec::new(),
        }
    }
}

pub fn load(path: &Path) -> Settings {
    let Ok(text) = fs::read_to_string(path) else { return Settings::default() };
    serde_json::from_str(&text).unwrap_or_else(|e| {
        log(format!("settings are unreadable, keeping a copy: {e}"));
        let _ = fs::rename(path, path.with_extension("broken.json"));
        Settings::default()
    })
}

/// Для видалення, коли оболонка вже не працює. Тека названа за `identifier` у tauri.conf.json.
pub fn own_wallpaper() -> Option<Wallpaper> {
    let folder = std::env::var_os("APPDATA")?;
    load(&Path::new(&folder).join("app.sill.desktop").join("settings.json")).own_wallpaper
}

pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    write_atomic(path, &serde_json::to_string_pretty(settings)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sill-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("settings.json")
    }

    #[test]
    fn missing_fields_use_defaults() {
        let path = temp("partial");
        fs::write(&path, r#"{"panels":false,"appearance":"dark","unknown":1}"#).unwrap();
        assert_eq!(load(&path), Settings { panels: false, look: Look { appearance: Appearance::Dark, ..Default::default() }, ..Default::default() });
    }

    #[test]
    fn round_trip() {
        let path = temp("round");
        let look = Look { blur: false, accent: Some("#2c5670".into()), wallpaper: Some(Wallpaper::Picture("day.jpg".into())), ..Default::default() };
        let s = Settings { panels: false, themes: vec![Theme { name: "Mine".into(), look: look.clone() }], look, ..Default::default() };
        save(&path, &s).unwrap();
        assert_eq!(load(&path), s);
    }

    #[test]
    fn broken_file_is_kept_aside() {
        let path = temp("broken");
        fs::write(&path, "{oops").unwrap();
        assert_eq!(load(&path), Settings::default());
        assert_eq!(fs::read_to_string(path.with_extension("broken.json")).unwrap(), "{oops");
    }
}
