use std::{env, fs, io::Write, path::PathBuf};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::CoTaskMemFree, LibraryLoader::GetModuleHandleW, Registry::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::*,
};

/// Локальна тека для журналу відновлення й логу.
pub fn data_dir() -> PathBuf {
    let dir = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_else(|| env::temp_dir().into())).join("Sill");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn log(message: impl AsRef<str>) {
    let path = data_dir().join("sill.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > 512 * 1024) {
        let _ = fs::remove_file(&path);
    }
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{seconds} [{}] {}", std::process::id(), message.as_ref());
    }
}

/// Запис через тимчасовий файл: збій посеред запису не псує попередню версію.
pub fn write_atomic(path: &std::path::Path, content: &(impl AsRef<[u8]> + ?Sized)) -> std::io::Result<()> {
    let temp = path.with_extension("tmp");
    fs::write(&temp, content)?;
    fs::rename(temp, path)
}

/// Рядок у розділі поточного користувача. `None` видаляє значення, відсутнє вже видалене.
pub fn set_registry_text(key: PCWSTR, name: PCWSTR, value: Option<&str>) -> Result<()> {
    let result = unsafe {
        match value {
            Some(value) => {
                let value = HSTRING::from(value);
                RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(value.as_ptr() as *const _), (value.len() as u32 + 1) * 2)
            }
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name),
        }
    };
    if value.is_none() && result == ERROR_FILE_NOT_FOUND { Ok(()) } else { result.ok() }
}

type WndProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// Невидиме вікно для повідомлень і таймерів потоку.
pub fn window(class: PCWSTR, proc: WndProc) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: class, ..Default::default() });
        CreateWindowExW(WS_EX_TOOLWINDOW, class, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)
    }
}

pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let found = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        found.ok().map(|_| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Рядок, який виділила система: копіюємо й звільняємо.
pub fn text(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}
