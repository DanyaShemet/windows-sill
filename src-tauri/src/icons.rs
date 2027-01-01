//! Справжні іконки програм і трея у PNG. React бере їх за адресою `icon://`, назва є відбитком пікселів.

use std::{
    collections::{HashMap, VecDeque, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    sync::{LazyLock, Mutex},
};
use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::HSTRING,
};

/// Програми на кшталт монітора температури малюють нову іконку щосекунди, тому старі викидаємо.
const LIMIT: usize = 400;
const APP_ICON: i32 = 96;

#[derive(Default)]
struct Store {
    png: HashMap<String, Vec<u8>>,
    order: VecDeque<String>,
}

impl Store {
    fn insert(&mut self, id: String, image: Vec<u8>, keep: bool) {
        if self.png.insert(id.clone(), image).is_some() || keep {
            return;
        }
        self.order.push_back(id);
        if self.order.len() > LIMIT && let Some(old) = self.order.pop_front() {
            self.png.remove(&old);
        }
    }
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Mutex::default);

pub fn png(id: &str) -> Option<Vec<u8>> {
    STORE.lock().unwrap().png.get(id).cloned()
}

/// Іконка програми, яку намалював помічник.
pub fn keep(id: String, png: Vec<u8>) {
    STORE.lock().unwrap().insert(id, png, true);
}

/// Готовий файл, наприклад обкладинка: браузер сам розпізнає формат.
pub fn store_image(bytes: Vec<u8>) -> String {
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    let id = format!("{:016x}", hash.finish());
    STORE.lock().unwrap().insert(id.clone(), bytes, false);
    id
}

/// `keep`: іконки програм потрібні весь час, іконки трея можна витіснити.
fn store(width: u32, height: u32, rgba: &[u8], keep: bool) -> Option<String> {
    let mut hash = DefaultHasher::new();
    (width, rgba).hash(&mut hash);
    let id = format!("{:016x}", hash.finish());
    let mut store = STORE.lock().unwrap();
    if !store.png.contains_key(&id) {
        store.insert(id.clone(), encode(width, height, rgba)?, keep);
    }
    Some(id)
}

pub fn encode(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    // Типове стиснення мініатюри шпалери триває понад 100 мс, а їх десятки.
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(out)
}

fn header(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        // Від'ємна висота: рядки згори донизу.
        bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, ..Default::default() },
        ..Default::default()
    }
}

/// Пікселі BGRA іконки, намальованої на суцільному тлі.
fn draw(icon: HICON, width: i32, height: i32, background: u8) -> Option<Vec<u8>> {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(dc), &header(width, height), DIB_RGB_COLORS, &mut bits, None, 0);
        let pixels = bitmap.ok().and_then(|bitmap| {
            let old = SelectObject(dc, bitmap.into());
            let size = (width * height * 4) as usize;
            std::ptr::write_bytes(bits as *mut u8, background, size);
            let drawn = DrawIconEx(dc, 0, 0, icon, width, height, 0, None, DI_NORMAL).is_ok();
            let _ = GdiFlush();
            let pixels = drawn.then(|| std::slice::from_raw_parts(bits as *const u8, size).to_vec());
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap.into());
            pixels
        });
        let _ = DeleteDC(dc);
        pixels
    }
}

/// Прозорість із різниці між чорним і білим тлом: так працюють і старі іконки з маскою без альфа-каналу.
fn with_alpha(black: &[u8], white: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(black.len());
    for (b, w) in black.as_chunks::<4>().0.iter().zip(white.as_chunks::<4>().0) {
        let alpha = 255 - (0..3).map(|i| w[i].saturating_sub(b[i])).min().unwrap_or(0);
        out.extend(straight([b[0], b[1], b[2], alpha]));
    }
    out
}

/// Помножений на прозорість BGRA у звичайний RGBA.
fn straight([b, g, r, a]: [u8; 4]) -> [u8; 4] {
    let c = |v: u8| if a == 0 { 0 } else { (v as u32 * 255 / a as u32).min(255) as u8 };
    [c(r), c(g), c(b), a]
}

/// Іконка просто з файлу програми: спільний кеш Windows після оновлення програми може довго віддавати стару.
pub fn from_file(path: &str) -> Option<String> {
    let mut icon = HICON::default();
    unsafe {
        let _ = SHDefExtractIconW(&HSTRING::from(path), 0, 0, Some(&mut icon), None, APP_ICON as u32);
        if icon.is_invalid() {
            return None;
        }
        let id = from_icon(icon, true);
        let _ = DestroyIcon(icon);
        id
    }
}

pub fn from_icon(icon: HICON, keep: bool) -> Option<String> {
    let mut size = BITMAP::default();
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let mono = info.hbmColor.is_invalid();
        let bitmap = if mono { info.hbmMask } else { info.hbmColor };
        GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&raw mut size as *mut _));
        let _ = DeleteObject(info.hbmMask.into());
        if mono {
            // Маска містить дві половини одна над одною.
            size.bmHeight /= 2;
        } else {
            let _ = DeleteObject(info.hbmColor.into());
        }
    }
    let (w, h) = (size.bmWidth, size.bmHeight);
    if !(1..=256).contains(&w) || !(1..=256).contains(&h) {
        return None;
    }
    store(w as u32, h as u32, &with_alpha(&draw(icon, w, h, 0)?, &draw(icon, w, h, 255)?), keep)
}

/// Іконка, яку для файлу або програми показує сама Windows.
pub fn from_item(item: &IShellItem) -> Option<String> {
    let (w, h, rgba) = pixels(item, APP_ICON, SIIGBF_ICONONLY)?;
    store(w, h, &rgba, true)
}

/// Іконка або мініатюра файлу: ширина, висота, RGBA.
pub fn pixels(item: &IShellItem, size: i32, flags: SIIGBF) -> Option<(u32, u32, Vec<u8>)> {
    use windows::core::Interface;
    unsafe {
        let bitmap = item.cast::<IShellItemImageFactory>().ok()?.GetImage(SIZE { cx: size, cy: size }, flags).ok()?;
        let mut size = BITMAP::default();
        GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&raw mut size as *mut _));
        let (w, h) = (size.bmWidth, size.bmHeight);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(dc, bitmap, 0, h as u32, Some(pixels.as_mut_ptr() as *mut _), &mut header(w, h), DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        if lines == 0 {
            return None;
        }
        Some((w as u32, h as u32, pixels.as_chunks::<4>().0.iter().flat_map(|p| straight(*p)).collect()))
    }
}

pub fn shell_item(path: &str) -> Option<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None).ok() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_comes_from_two_backgrounds() {
        // Прозорий, непрозорий синій (BGR) і напівпрозорий червоний пікселі.
        let black = [0, 0, 0, 0, 200, 0, 0, 0, 0, 0, 128, 0];
        let white = [255, 255, 255, 0, 200, 0, 0, 0, 127, 127, 255, 0];
        assert_eq!(with_alpha(&black, &white), [0, 0, 0, 0, 0, 0, 200, 255, 255, 0, 0, 128]);
    }

    #[test]
    fn same_pixels_share_one_id() {
        let a = store(1, 1, &[1, 2, 3, 255], true).unwrap();
        assert_eq!(store(1, 1, &[1, 2, 3, 255], true).unwrap(), a);
        assert_ne!(store(1, 1, &[1, 2, 4, 255], true).unwrap(), a);
        assert!(png(&a).unwrap().starts_with(b"\x89PNG"));
    }
}
