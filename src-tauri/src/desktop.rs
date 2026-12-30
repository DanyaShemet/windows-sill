//! Іконки столу: «Цей ПК», Кошик і файли. Оболонка Windows вимагає COM і цикл повідомлень, тому окремий потік.

use crate::{
    icons,
    tasks::take_foreground_right,
    util::{log, text, window},
};
use serde::Serialize;
use std::{cell::RefCell, fs, os::windows::fs::MetadataExt, path::{Path, PathBuf}, sync::atomic::*, thread};
use windows::{
    Win32::{
        Foundation::*,
        Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM},
        System::{Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree}, Ole::OleInitialize, Registry::*},
        UI::{
            Shell::{Common::ITEMIDLIST, *},
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

const WM_CHANGED: u32 = WM_APP + 1;
const WM_MENU: u32 = WM_APP + 2;
const WM_DELETE: u32 = WM_APP + 3;
const WM_SYSTEM_ICONS: u32 = WM_APP + 4;
const TIMER_REFRESH: usize = 1;
const FIRST_COMMAND: u32 = 1;
const LAST_COMMAND: u32 = 0x7FFF;
/// Наш пункт меню: у «Цього ПК» й Кошика свого видалення немає.
const HIDE_COMMAND: u32 = LAST_COMMAND + 1;

const THIS_PC: &str = "shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
const RECYCLE_BIN: &str = "shell:::{645FF040-5081-101B-9F08-00AA002F954E}";
/// Те саме місце, яке змінює вікно Windows «Параметри піктограм робочого стола». 1 означає приховано.
const HIDDEN_ICONS: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel");

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Item {
    /// Шлях або назва в оболонці.
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
}

type Listener = Box<dyn Fn(Vec<Item>)>;

thread_local! {
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
    /// Відкрите меню: воно саме домальовує підменю на кшталт «Надіслати».
    static MENU: RefCell<Option<IContextMenu2>> = const { RefCell::new(None) };
}
static MAIN: AtomicIsize = AtomicIsize::new(0);

pub fn start(listener: impl Fn(Vec<Item>) + Send + 'static) {
    thread::spawn(move || {
        if let Err(e) = run(Box::new(listener)) {
            log(format!("desktop icons are not available: {e}"));
        }
    });
}

/// Рідне меню одного або кількох файлів біля курсора.
pub fn show_menu(ids: Vec<String>) {
    send(WM_MENU, ids);
}

/// Переносить файли столу до Кошика, а «Цей ПК» і Кошик прибирає зі столу.
pub fn delete(ids: Vec<String>) {
    send(WM_DELETE, ids);
}

/// Показує або ховає «Цей ПК» і Кошик разом.
pub fn show_system_icons(show: bool) {
    let main = HWND(MAIN.load(Ordering::Relaxed) as *mut _);
    let _ = unsafe { PostMessageW(Some(main), WM_SYSTEM_ICONS, WPARAM(show as usize), LPARAM(0)) };
}

fn send(message: u32, ids: Vec<String>) {
    let main = HWND(MAIN.load(Ordering::Relaxed) as *mut _);
    let ids = Box::into_raw(Box::new(ids));
    unsafe {
        if PostMessageW(Some(main), message, WPARAM(0), LPARAM(ids as isize)).is_err() {
            drop(Box::from_raw(ids));
        }
    }
}

fn run(listener: Listener) -> Result<()> {
    unsafe {
        OleInitialize(None)?;
        let main = window(w!("SillDesktop"), wndproc)?;
        LISTENER.set(Some(listener));
        MAIN.store(main.0 as isize, Ordering::Relaxed);
        // Порожній шлях означає весь стіл: файли користувача, спільні файли й Кошик.
        let mut root = ITEMIDLIST::default();
        let entry = SHChangeNotifyEntry { pidl: &mut root, fRecursive: FALSE };
        let events = SHCNE_DISKEVENTS.0 | SHCNE_UPDATEIMAGE.0 | SHCNE_ASSOCCHANGED.0;
        if SHChangeNotifyRegister(main, SHCNRF_InterruptLevel | SHCNRF_ShellLevel, events as i32, WM_CHANGED, 1, &entry) == 0 {
            log("desktop changes are not tracked");
        }
        SetTimer(Some(main), TIMER_REFRESH, 1, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CHANGED => {
                SetTimer(Some(h), TIMER_REFRESH, 300, None);
            }
            WM_TIMER if wp.0 == TIMER_REFRESH => {
                let _ = KillTimer(Some(h), TIMER_REFRESH);
                let items = items();
                LISTENER.with_borrow(|l| {
                    if let Some(l) = l {
                        l(items);
                    }
                });
            }
            WM_MENU => {
                let ids = Box::from_raw(lp.0 as *mut Vec<String>);
                if let Err(e) = menu(h, &ids) {
                    log(format!("desktop menu: {e}"));
                }
                MENU.set(None);
            }
            WM_DELETE => {
                let ids = Box::from_raw(lp.0 as *mut Vec<String>);
                hide_system(h, &ids);
                let folders: Vec<PathBuf> = [FOLDERID_Desktop, FOLDERID_PublicDesktop].iter().filter_map(folder).collect();
                let files: Vec<&String> = ids.iter().filter(|id| Path::new(id).parent().is_some_and(|p| folders.iter().any(|f| f == p))).collect();
                if !files.is_empty() && let Err(e) = recycle(h, &files) {
                    log(format!("desktop files were not deleted: {e}"));
                }
            }
            WM_SYSTEM_ICONS => {
                for id in [THIS_PC, RECYCLE_BIN] {
                    set_hidden(id, wp.0 == 0);
                }
                SetTimer(Some(h), TIMER_REFRESH, 1, None);
            }
            WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM => {
                let menu = MENU.with_borrow(Clone::clone);
                if let Some(m) = menu {
                    let _ = m.HandleMenuMsg(msg, wp, lp);
                }
            }
            _ => return DefWindowProcW(h, msg, wp, lp),
        }
    }
    LRESULT(0)
}

/// Елементи просто зі столу. Він поєднує особисту й спільну теки, а меню кількох файлів вимагає спільного батька.
fn on_desktop(ids: &[String]) -> Result<Vec<IShellItem>> {
    let mut out = Vec::new();
    unsafe {
        let desktop: IShellItem = SHCreateItemFromIDList(&ITEMIDLIST::default())?;
        let items: IEnumShellItems = desktop.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut next = [None];
            if items.Next(&mut next, None).is_err() {
                break;
            }
            let [Some(item)] = next else { break };
            let name = item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).map(text).unwrap_or_default();
            if ids.iter().any(|id| id.trim_start_matches("shell:").eq_ignore_ascii_case(&name)) {
                out.push(item);
            }
        }
    }
    Ok(out)
}

/// Меню Провідника для всіх файлів одразу.
fn context_menu(ids: &[String]) -> Result<IContextMenu> {
    unsafe {
        if let [id] = ids {
            return icons::shell_item(id).ok_or_else(Error::empty)?.BindToHandler(None, &BHID_SFUIObject);
        }
        let lists: Vec<*const ITEMIDLIST> = on_desktop(ids)?.iter().filter_map(|i| SHGetIDListFromObject(i).ok()).map(|p| p.cast_const()).collect();
        let array = SHCreateShellItemArrayFromIDLists(&lists);
        for list in lists {
            CoTaskMemFree(Some(list as *const _));
        }
        array?.BindToHandler(None, &BHID_SFUIObject)
    }
}

/// Windows сама питає дозволу адміністратора для спільних файлів і попереджає, якщо файл не вміститься в Кошик.
fn recycle(owner: HWND, files: &[&String]) -> Result<()> {
    unsafe {
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        operation.SetOwnerWindow(owner)?;
        operation.SetOperationFlags(FOF_ALLOWUNDO | FOF_WANTNUKEWARNING | FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD)?;
        for item in files.iter().filter_map(|f| icons::shell_item(f)) {
            operation.DeleteItem(&item, None)?;
        }
        operation.PerformOperations()
    }
}

fn menu(owner: HWND, ids: &[String]) -> Result<()> {
    unsafe {
        let context = context_menu(ids)?;
        let popup = CreatePopupMenu()?;
        let filled = context.QueryContextMenu(popup, 0, FIRST_COMMAND, LAST_COMMAND, CMF_NORMAL);
        if filled.is_err() {
            let _ = DestroyMenu(popup);
            return filled.ok();
        }
        if ids.iter().any(|id| is_system(id)) {
            let _ = AppendMenuW(popup, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(popup, MF_STRING, HIDE_COMMAND as usize, w!("Remove from desktop"));
        }
        MENU.set(context.cast().ok());
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Без активного вікна меню не закрилося б кліком повз нього.
        take_foreground_right();
        let _ = SetForegroundWindow(owner);
        let chosen = TrackPopupMenuEx(popup, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, at.x, at.y, owner, None).0 as u32;
        let _ = DestroyMenu(popup);
        if chosen < FIRST_COMMAND {
            return Ok(());
        }
        if chosen == HIDE_COMMAND {
            hide_system(owner, ids);
            return Ok(());
        }
        let info = CMINVOKECOMMANDINFO {
            cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
            hwnd: owner,
            lpVerb: PCSTR((chosen - FIRST_COMMAND) as usize as *const u8),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        context.InvokeCommand(&info)
    }
}

fn is_system(id: &str) -> bool {
    [THIS_PC, RECYCLE_BIN].contains(&id)
}

fn class_id(id: &str) -> HSTRING {
    HSTRING::from(id.trim_start_matches("shell:::"))
}

fn is_hidden(id: &str) -> bool {
    let mut hidden = 0u32;
    let mut size = 4;
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, HIDDEN_ICONS, &class_id(id), RRF_RT_REG_DWORD, None, Some(&raw mut hidden as *mut _), Some(&mut size)) };
    found.is_ok() && hidden != 0
}

fn set_hidden(id: &str, hidden: bool) {
    let value = hidden as u32;
    let result = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, HIDDEN_ICONS, &class_id(id), REG_DWORD.0, Some(&raw const value as *const _), 4) };
    if result.is_err() {
        log(format!("desktop icon was not changed: {result:?}"));
    }
}

fn hide_system(main: HWND, ids: &[String]) {
    for id in ids.iter().filter(|id| is_system(id)) {
        set_hidden(id, true);
    }
    unsafe { SetTimer(Some(main), TIMER_REFRESH, 1, None) };
}

fn folder(id: &GUID) -> Option<PathBuf> {
    unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok().map(|p| text(p).into())
}

fn items() -> Vec<Item> {
    let hidden = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;
    let mut files: Vec<(bool, Item)> = [FOLDERID_Desktop, FOLDERID_PublicDesktop]
        .iter()
        .filter_map(folder)
        .filter_map(|f| fs::read_dir(f).ok())
        .flatten()
        .flatten()
        .filter_map(|f| {
            let info = f.metadata().ok().filter(|m| m.file_attributes() & hidden == 0)?;
            Some((!info.is_dir(), item(&f.path().to_string_lossy())?))
        })
        .collect();
    files.sort_by_key(|(file, i)| (*file, i.name.to_lowercase()));
    [THIS_PC, RECYCLE_BIN].into_iter().filter(|id| !is_hidden(id)).filter_map(item).chain(files.into_iter().map(|(_, i)| i)).collect()
}

fn item(id: &str) -> Option<Item> {
    let item = icons::shell_item(id)?;
    let name = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok().map(text)?;
    Some(Item { id: id.into(), name, icon: icons::from_item(&item) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_desktop_shares_a_menu() {
        unsafe {
            let _ = OleInitialize(None);
        }
        let ids: Vec<String> = items().into_iter().map(|i| i.id).collect();
        let files: Vec<String> = ids.iter().filter(|id| !id.starts_with("shell:")).cloned().collect();
        assert_eq!(on_desktop(&files).unwrap().len(), files.len());
        for some in [&ids[..ids.len().min(1)], &ids[..], &files[..]] {
            if some.is_empty() {
                continue;
            }
            let context = context_menu(some).unwrap();
            unsafe {
                let popup = CreatePopupMenu().unwrap();
                assert!(context.QueryContextMenu(popup, 0, FIRST_COMMAND, 0x7FFF, CMF_NORMAL).is_ok());
                let _ = DestroyMenu(popup);
            }
        }
    }

    #[test]
    fn files_go_to_the_bin() {
        unsafe {
            let _ = OleInitialize(None);
        }
        let root = std::env::temp_dir().join(format!("sill-test-{}", std::process::id()));
        let ids: Vec<String> = ["one", "two"]
            .iter()
            .map(|name| {
                fs::create_dir_all(root.join(name)).unwrap();
                let file = root.join(name).join("file.txt");
                fs::write(&file, name).unwrap();
                file.to_string_lossy().into_owned()
            })
            .collect();
        recycle(HWND::default(), &ids.iter().collect::<Vec<_>>()).unwrap();
        assert!(ids.iter().all(|f| !Path::new(f).exists()));
        let _ = fs::remove_dir_all(root);
    }
}
