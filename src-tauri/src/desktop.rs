//! Іконки столу: «Цей ПК», Кошик і файли. Оболонка Windows вимагає COM і цикл повідомлень, тому окремий потік.

use crate::{
    icons,
    tasks::take_foreground_right,
    util::{log, text, window},
};
use serde::Serialize;
use std::{cell::RefCell, fs, os::windows::fs::MetadataExt, path::PathBuf, sync::atomic::*, thread};
use windows::{
    Win32::{
        Foundation::*,
        Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM},
        System::Ole::OleInitialize,
        UI::{
            Shell::{Common::ITEMIDLIST, *},
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

const WM_CHANGED: u32 = WM_APP + 1;
const WM_MENU: u32 = WM_APP + 2;
const TIMER_REFRESH: usize = 1;
const FIRST_COMMAND: u32 = 1;

const THIS_PC: &str = "shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
const RECYCLE_BIN: &str = "shell:::{645FF040-5081-101B-9F08-00AA002F954E}";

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

/// Рідне меню файлу біля курсора.
pub fn show_menu(id: String) {
    let main = HWND(MAIN.load(Ordering::Relaxed) as *mut _);
    let id = Box::into_raw(Box::new(id));
    unsafe {
        if PostMessageW(Some(main), WM_MENU, WPARAM(0), LPARAM(id as isize)).is_err() {
            drop(Box::from_raw(id));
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
        let events = SHCNE_DISKEVENTS.0 | SHCNE_UPDATEIMAGE.0;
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
                let id = Box::from_raw(lp.0 as *mut String);
                if let Err(e) = menu(h, &id) {
                    log(format!("desktop menu: {e}"));
                }
                MENU.set(None);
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

fn menu(owner: HWND, id: &str) -> Result<()> {
    unsafe {
        let item = icons::shell_item(id).ok_or_else(Error::empty)?;
        let context: IContextMenu = item.BindToHandler(None, &BHID_SFUIObject)?;
        let popup = CreatePopupMenu()?;
        let filled = context.QueryContextMenu(popup, 0, FIRST_COMMAND, 0x7FFF, CMF_NORMAL);
        if filled.is_err() {
            let _ = DestroyMenu(popup);
            return filled.ok();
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
    [THIS_PC, RECYCLE_BIN].into_iter().filter_map(item).chain(files.into_iter().map(|(_, i)| i)).collect()
}

fn item(id: &str) -> Option<Item> {
    let item = icons::shell_item(id)?;
    let name = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok().map(text)?;
    Some(Item { id: id.into(), name, icon: icons::from_item(&item) })
}
