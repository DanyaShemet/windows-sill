#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod badges;
mod bars;
mod desktop;
mod glass;
mod guard;
mod icons;
mod keyboard;
mod launcher;
mod media;
mod mixer;
mod occupancy;
mod quick;
mod recovery;
mod settings;
mod system;
mod tasks;
mod thumbnails;
mod tray;
mod util;
mod wallpaper;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pid = || args.get(1).and_then(|p| p.parse().ok());
    match (args.first().map(String::as_str), pid()) {
        (Some("--shell"), Some(guard)) => app::run(guard),
        (Some("--guard"), Some(shell)) => guard::attach(shell),
        (Some("--restore"), _) => recovery::restore(),
        _ => guard::launch(),
    }
}
