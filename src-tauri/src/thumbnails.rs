//! Живі мініатюри вікон. DWM малює їх просто у вікні смуги або дока. Усе виконується лише в головному потоці.

use serde::Deserialize;
use std::{cell::RefCell, collections::HashMap};
use windows::Win32::{
    Foundation::{HWND, RECT, TRUE},
    Graphics::Dwm::*,
};

/// Місце для мініатюри в CSS-пікселях.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Slot {
    id: i64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

thread_local!(static SHOWN: RefCell<HashMap<isize, Vec<isize>>> = RefCell::default());

/// Вписує вікно в місце без збільшення й спотворення.
fn fit(slot: Slot, source: (i32, i32), scale: f64) -> RECT {
    let (w, h) = (source.0.max(1) as f64, source.1.max(1) as f64);
    let (max_w, max_h) = (slot.width * scale, slot.height * scale);
    let zoom = (max_w / w).min(max_h / h).min(1.0);
    let left = slot.x * scale + (max_w - w * zoom) / 2.0;
    let top = slot.y * scale + (max_h - h * zoom) / 2.0;
    RECT { left: left.round() as i32, top: top.round() as i32, right: (left + w * zoom).round() as i32, bottom: (top + h * zoom).round() as i32 }
}

pub fn set(target: HWND, slots: &[Slot], scale: f64) {
    SHOWN.with_borrow_mut(|all| unsafe {
        for old in all.remove(&(target.0 as isize)).unwrap_or_default() {
            let _ = DwmUnregisterThumbnail(old);
        }
        let mut shown = Vec::new();
        for slot in slots {
            let Ok(thumbnail) = DwmRegisterThumbnail(target, HWND(slot.id as isize as *mut _)) else { continue };
            shown.push(thumbnail);
            let size = DwmQueryThumbnailSourceSize(thumbnail).unwrap_or_default();
            let properties = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE,
                rcDestination: fit(*slot, (size.cx, size.cy), scale),
                fVisible: TRUE,
                ..Default::default()
            };
            let _ = DwmUpdateThumbnailProperties(thumbnail, &properties);
        }
        all.insert(target.0 as isize, shown);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_and_centres() {
        let slot = Slot { id: 0, x: 10.0, y: 20.0, width: 100.0, height: 50.0 };
        assert_eq!(fit(slot, (4000, 1000), 2.0), RECT { left: 20, top: 65, right: 220, bottom: 115 });
        // Маленьке вікно не розтягується.
        assert_eq!(fit(slot, (40, 20), 1.0), RECT { left: 40, top: 35, right: 80, bottom: 55 });
    }
}
