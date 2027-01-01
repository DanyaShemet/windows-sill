#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autostart;
mod badges;
mod bars;
mod desktop;
mod developer;
mod glass;
mod gpu;
mod guard;
mod icons;
mod keyboard;
mod launcher;
mod linux;
mod media;
mod mixer;
mod occupancy;
mod processes;
mod quick;
mod recovery;
mod sessions;
mod settings;
mod system;
mod tasks;
mod terminal;
mod thumbnails;
mod tray;
mod update;
mod util;
mod wallpaper;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pid = || args.get(1).and_then(|p| p.parse().ok());
    match (args.first().map(String::as_str), pid()) {
        (Some("--shell"), Some(guard)) => app::run(guard, args.iter().any(|a| a == guard::QUIET)),
        (Some("--guard"), Some(shell)) => guard::attach(shell),
        (Some("--restore"), _) => guard::restore_at_sign_in(),
        (Some(launcher::ICONS), _) => launcher::send_icons(),
        (Some("--quit"), _) => guard::quit(),
        (Some("--uninstall"), _) => {
            guard::quit();
            if let Err(e) = autostart::set(false) {
                util::log(format!("autostart was not removed: {e}"));
            }
            launcher::forget();
            wallpaper::give_back(settings::own_wallpaper());
        }
        (Some(guard::AUTOSTART), _) => guard::launch(true),
        _ => guard::launch(false),
    }
}
