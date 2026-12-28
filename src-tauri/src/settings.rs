use crate::util::{log, write_atomic};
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Без смуги немає трея й годинника, тому острів і док працюють лише разом із нею.
    pub bar: bool,
    pub appearance: Appearance,
    pub blur: bool,
    /// Панель іконок біля лівого краю замість іконок на столі.
    pub icons: bool,
    /// Панель іконок не ховається.
    pub icons_open: bool,
    pub widgets: bool,
    /// `None`, доки стіл не змінювали: розкладку підбирає інтерфейс під розмір екрана.
    pub layout: Option<Vec<Widget>>,
    /// Програми, чиї іконки трея видно завжди.
    pub tray_shown: Vec<String>,
    pub island: bool,
    /// Док разом із «Пуском» замінює рідну панель завдань.
    pub dock: bool,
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
            bar: true, appearance: Appearance::System, blur: true, icons: true, icons_open: false, widgets: true, layout: None, tray_shown: Vec::new(), island: true, dock: true, dock_wide: false, dock_pins: None, start_groups: Vec::new() }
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
        fs::write(&path, r#"{"bar":false,"unknown":1}"#).unwrap();
        assert_eq!(load(&path), Settings { bar: false, ..Default::default() });
    }

    #[test]
    fn round_trip() {
        let path = temp("round");
        let s = Settings { dock: false, appearance: Appearance::Dark, ..Default::default() };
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
