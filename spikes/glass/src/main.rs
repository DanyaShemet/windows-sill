//! Прототип 1: скло над тим, що лежить під прозорим вікном Tauri.
//!
//! `spike-glass [none|acrylic|region|composition]... [--pattern] [--seconds N] [--at X Y] [--phys X Y]` (координати логічні)

mod composition;

use std::time::Duration;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use windows::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn},
};

const W: f64 = 300.0;
const H: f64 = 180.0;
const RADIUS: f64 = 30.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str, offset: usize| args.iter().position(|a| a == name).and_then(|i| args.get(i + offset)).and_then(|v| v.parse::<f64>().ok());
    let modes: Vec<String> = args.iter().filter(|a| ["none", "acrylic", "region", "composition"].contains(&a.as_str())).cloned().collect();
    let (x, y) = (value("--at", 1).unwrap_or(60.0), value("--at", 2).unwrap_or(500.0));
    let physical = (value("--phys", 1), value("--phys", 2));
    let seconds = value("--seconds", 1).unwrap_or(20.0);
    let pattern = args.iter().any(|a| a == "--pattern");

    tauri::Builder::default()
        .setup(move |app| {
            let base = |label: &str, url: String| {
                WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
                    .decorations(false)
                    .shadow(false)
                    .resizable(false)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .focused(false)
            };
            if pattern {
                let w = base("pattern", "pattern.html".into()).position(x - 20.0, y - 20.0).inner_size(modes.len() as f64 * (W + 20.0) + 20.0, H + 40.0).build()?;
                if let (Some(px), Some(py)) = physical {
                    w.set_position(tauri::PhysicalPosition::new(px as i32 - 20, py as i32 - 20))?;
                }
            }
            let mut glasses = Vec::new();
            let dispatcher = composition::dispatcher()?;
            for (i, mode) in modes.iter().enumerate() {
                let w = base(&format!("{mode}-{i}"), format!("index.html#{mode}")).transparent(true).position(x + i as f64 * (W + 20.0), y).inner_size(W, H).build()?;
                if let (Some(px), Some(py)) = physical {
                    // Кілька моніторів із різним масштабом: логічні координати неоднозначні.
                    w.set_position(tauri::PhysicalPosition::new(px as i32 + i as i32 * 320, py as i32))?;
                }
                let scale = w.scale_factor()?;
                let hwnd = HWND(w.hwnd()?.0);
                match mode.as_str() {
                    "acrylic" => window_vibrancy::apply_acrylic(&w, Some((250, 249, 244, 80)))?,
                    "region" => {
                        window_vibrancy::apply_acrylic(&w, Some((250, 249, 244, 80)))?;
                        let (pw, ph, d) = ((W * scale) as i32, (H * scale) as i32, (RADIUS * 2.0 * scale) as i32);
                        unsafe { SetWindowRgn(hwnd, Some(CreateRoundRectRgn(0, 0, pw + 1, ph + 1, d, d)), true) };
                    }
                    "composition" => glasses.push(composition::apply(hwnd, (RADIUS * scale) as f32)?),
                    _ => {}
                }
                println!("{mode}: ok, scale={scale}");
            }
            // Об'єкти Composition прив'язані до головного потоку й мають жити до кінця процесу.
            Box::leak(Box::new((glasses, dispatcher)));
            let handle = app.app_handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs_f64(seconds));
                handle.exit(0);
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("tauri");
}
