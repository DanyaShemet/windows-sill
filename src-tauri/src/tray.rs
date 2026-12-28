//! Іконки трея. Власне вікно `Shell_TrayWnd` стоїть перед вікном Explorer, читає повідомлення програм
//! і пересилає їх далі, тому рідний трей лишається повним. Окремий потік.

use crate::{
    icons,
    tasks::take_foreground_right,
    util::{log, process_path, window},
};
use serde::Serialize;
use std::{
    cell::RefCell,
    sync::{Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

const TRAY_CLASS: PCWSTR = w!("Shell_TrayWnd");
const TIMER_WATCH: usize = 1;
const TIMER_JOIN: usize = 2;
/// Новий Explorer має спершу спокійно запуститися: поки поруч є чуже вікно трея, він поводиться інакше.
const EXPLORER_START: u32 = 6000;
/// Зміна іконки невдовзі після кліку означає, що повідомлення прочитано.
const READING: Duration = Duration::from_secs(60);

/// Гучність, мережа й живлення: їх показує системна частина смуги.
const SYSTEM_ICONS: [u128; 3] = [0x7820ae73_23e3_4229_82c1_e41cb67d5b9c, 0x7820ae74_23e3_4229_82c1_e41cb67d5b9c, 0x7820ae75_23e3_4229_82c1_e41cb67d5b9c];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TrayItem {
    pub id: String,
    /// Назва програми, за якою запам'ятовується «Завжди показувати».
    pub app: String,
    pub tip: String,
    pub icon: String,
    pub attention: bool,
}

/// Чи хоче програма уваги. Позначки намальовані в самій іконці, тож дивимося на її зміни.
#[derive(Clone, Debug, Default)]
struct Attention {
    calm: Option<String>,
    dismissed: Option<String>,
    opened: Option<Instant>,
    balloon: bool,
}

impl Attention {
    fn icon_changed(&mut self, icon: &str, now: Instant) {
        let reading = self.opened.is_some_and(|t| now - t < READING);
        if self.calm.is_none() || reading {
            self.calm = Some(icon.into());
        }
        self.dismissed = None;
    }

    fn opened(&mut self, icon: Option<&str>, now: Instant) {
        self.opened = Some(now);
        self.dismissed = icon.map(Into::into);
        self.balloon = false;
    }

    fn wanted(&self, icon: &str) -> bool {
        self.balloon || self.calm.as_deref() != Some(icon) && self.dismissed.as_deref() != Some(icon)
    }
}

#[derive(Clone, Default)]
struct Item {
    hwnd: u32,
    uid: u32,
    guid: u128,
    callback: u32,
    version: u32,
    hidden: bool,
    tip: String,
    app: String,
    icon: Option<String>,
    attention: Attention,
}

impl Item {
    fn id(&self) -> String {
        if self.guid != 0 { format!("{:032x}", self.guid) } else { format!("{}:{}", self.hwnd, self.uid) }
    }
}

static ITEMS: Mutex<Vec<Item>> = Mutex::new(Vec::new());

struct Context {
    main: HWND,
    /// Вікно, яке бачать програми. Немає, поки Explorer перезапускається.
    catcher: Option<HWND>,
    listener: Box<dyn Fn(Vec<TrayItem>)>,
    sent: Vec<TrayItem>,
    /// Поява нашого вікна вже запланована.
    joining: bool,
}

thread_local!(static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) });

fn with<R>(f: impl FnOnce(&mut Context) -> R) -> Option<R> {
    CONTEXT.with(|c| c.try_borrow_mut().ok()?.as_mut().map(f))
}

pub struct Tray {
    main: isize,
    thread: Option<JoinHandle<()>>,
}

impl Tray {
    pub fn start(listener: impl Fn(Vec<TrayItem>) + Send + 'static) -> Result<Self> {
        let (send, receive) = mpsc::channel();
        let thread = thread::spawn(move || run(Box::new(listener), send));
        let main = receive.recv().map_err(|_| Error::from(E_FAIL))??;
        Ok(Self { main, thread: Some(thread) })
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.main as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(listener: Box<dyn Fn(Vec<TrayItem>)>, ready: mpsc::Sender<Result<isize>>) {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let main = match window(w!("SillTray"), wndproc) {
            Ok(h) => h,
            Err(e) => {
                let _ = ready.send(Err(e));
                return;
            }
        };
        CONTEXT.set(Some(Context { main, catcher: None, listener, sent: Vec::new(), joining: true }));
        let _ = ready.send(Ok(main.0 as isize));
        SetTimer(Some(main), TIMER_WATCH, 250, None);
        SetTimer(Some(main), TIMER_JOIN, 1, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
        leave();
        ITEMS.lock().unwrap().clear();
        with(publish);
    }
}

// ---------- вікно перед Explorer ----------

/// Панель завдань Explorer, навіть коли перед нею стоїть наше вікно.
pub fn explorer_taskbar() -> Option<HWND> {
    let mut prev = None;
    while let Ok(h) = unsafe { FindWindowExW(None, prev, TRAY_CLASS, None) } {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        if pid != std::process::id() {
            return Some(h);
        }
        prev = Some(h);
    }
    None
}

fn to_front(h: HWND) {
    unsafe {
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

fn join() -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(catch), hInstance: instance.into(), lpszClassName: TRAY_CLASS, ..Default::default() });
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, TRAY_CLASS, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)?;
        // Інакше програми з вищими правами не змогли б надіслати нам WM_COPYDATA.
        let _ = ChangeWindowMessageFilterEx(h, WM_COPYDATA, MSGFLT_ALLOW, None);
        to_front(h);
        with(|c| c.catcher = Some(h));
        // Програми у відповідь додають свої іконки наново: інакше ми не знали б про вже наявні.
        SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0))
    }
}

fn leave() {
    if let Some(Some(h)) = with(|c| c.catcher.take()) {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

fn watch() {
    let Some((main, catcher, joining)) = with(|c| (c.main, c.catcher, c.joining)) else { return };
    match (explorer_taskbar(), catcher) {
        (None, Some(_)) => {
            log("explorer is gone, tray steps aside");
            leave();
        }
        (Some(_), None) if !joining => {
            with(|c| c.joining = true);
            unsafe { SetTimer(Some(main), TIMER_JOIN, EXPLORER_START, None) };
        }
        (Some(_), Some(h)) if unsafe { FindWindowW(TRAY_CLASS, None) }.ok() != Some(h) => to_front(h),
        _ => {}
    }
    // Програма, що впала, іконку за собою не прибирає.
    let mut items = ITEMS.lock().unwrap();
    let before = items.len();
    items.retain(|i| unsafe { IsWindow(Some(owner(i.hwnd))) }.as_bool());
    let changed = items.len() != before;
    drop(items);
    if changed {
        with(publish);
    }
}

extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_TIMER if wp.0 == TIMER_WATCH => watch(),
            WM_TIMER => {
                let _ = KillTimer(Some(h), wp.0);
                with(|c| c.joining = false);
                // Якщо Explorer знову зник, наступну спробу призначить watch.
                if explorer_taskbar().is_some()
                    && let Err(e) = join() {
                    log(format!("tray is not available: {e}"));
                }
            }
            WM_CLOSE => PostQuitMessage(0),
            _ => return DefWindowProcW(h, msg, wp, lp),
        }
        LRESULT(0)
    }
}

extern "system" fn catch(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg != WM_COPYDATA {
            return DefWindowProcW(h, msg, wp, lp);
        }
        let data = &*(lp.0 as *const COPYDATASTRUCT);
        let known = data.dwData == 1 && !data.lpData.is_null() && {
            let bytes = std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize);
            let known = Message::parse(bytes).is_some_and(|m| receive(&mut ITEMS.lock().unwrap(), &m));
            with(publish);
            known
        };
        let answer = explorer_taskbar().map_or(0, |taskbar| match data.dwData {
            0 if data.cbData as usize == size_of::<AppBarMessage>() => forward_appbar(taskbar, wp, &*(data.lpData as *const AppBarMessage)),
            _ => forward(taskbar, wp, data),
        });
        // На повторне додавання Explorer відповідає помилкою, бо іконка в нього вже є.
        LRESULT(if known { 1 } else { answer as isize })
    }
}

fn forward(taskbar: HWND, sender: WPARAM, data: &COPYDATASTRUCT) -> usize {
    let mut answer = 0usize;
    unsafe { SendMessageTimeoutW(taskbar, WM_COPYDATA, sender, LPARAM(&raw const *data as isize), SMTO_ABORTIFHUNG, 2000, Some(&mut answer)) };
    answer
}

/// Дані SHAppBarMessage з 32-бітними дескрипторами: `cbSize`, вікно, повідомлення, край, прямокутник, lParam.
type AppBarData = [u32; 10];

#[repr(C)]
#[derive(Clone, Copy)]
struct AppBarMessage {
    data: AppBarData,
    message: u32,
    _pad: u32,
    /// Ті самі дані для відповіді. Пам'ять виділено для процесу, якому належить вікно трея, тобто для нас.
    shared: u64,
    source: u32,
    _pad2: u32,
}

/// Explorer не може прочитати пам'ять, виділену для нас, тому даємо йому копію, а відповідь переносимо назад.
/// Без цього жодна програма не могла б зарезервувати місце на екрані, і наша смуга теж.
fn forward_appbar(taskbar: HWND, sender: WPARAM, original: &AppBarMessage) -> usize {
    let mut message = *original;
    let (ours, mut theirs) = (std::process::id(), 0);
    let mut copy = HANDLE::default();
    unsafe {
        GetWindowThreadProcessId(taskbar, Some(&mut theirs));
        if original.shared != 0 {
            let source = SHLockShared(HANDLE(original.shared as *mut _), ours) as *const AppBarData;
            if source.is_null() {
                return 0;
            }
            copy = SHAllocShared(Some(source as *const _), size_of::<AppBarData>() as u32, theirs);
            let _ = SHUnlockShared(source as *const _);
            message.shared = copy.0 as u64;
        }
        let answer = forward(taskbar, sender, &COPYDATASTRUCT { dwData: 0, cbData: size_of::<AppBarMessage>() as u32, lpData: &raw mut message as *mut _ });
        if !copy.is_invalid() {
            let (from, to) = (SHLockShared(copy, theirs) as *const AppBarData, SHLockShared(HANDLE(original.shared as *mut _), ours) as *mut AppBarData);
            if !from.is_null() && !to.is_null() {
                *to = *from;
            }
            let _ = SHUnlockShared(from as *const _);
            let _ = SHUnlockShared(to as *const _);
            let _ = SHFreeShared(copy, theirs);
        }
        answer
    }
}

fn publish(c: &mut Context) {
    let items: Vec<TrayItem> = ITEMS
        .lock()
        .unwrap()
        .iter()
        .filter(|i| !i.hidden && !SYSTEM_ICONS.contains(&i.guid))
        .filter_map(|i| {
            let icon = i.icon.clone()?;
            let tip = if i.tip.is_empty() { i.app.trim_end_matches(".exe").to_string() } else { i.tip.clone() };
            Some(TrayItem { id: i.id(), app: i.app.clone(), tip, attention: i.attention.wanted(&icon), icon })
        })
        .collect();
    if items != c.sent {
        c.sent = items.clone();
        (c.listener)(items);
    }
}

// ---------- повідомлення ----------

#[derive(Debug, Default, PartialEq)]
struct Message {
    kind: u32,
    hwnd: u32,
    uid: u32,
    guid: u128,
    callback: Option<u32>,
    icon: Option<u32>,
    tip: Option<String>,
    hidden: Option<bool>,
    balloon: bool,
    version: u32,
}

impl Message {
    /// `{ magic, message, NOTIFYICONDATAW }`. Дескриптори тут завжди 32-бітні.
    fn parse(b: &[u8]) -> Option<Self> {
        let data = b.get(8..)?;
        let number = |o: usize| data.get(o..o + 4).map_or(0, |s| u32::from_le_bytes(s.try_into().unwrap()));
        let string = |o: usize, chars: usize| {
            let raw = data.get(o..o + chars * 2).unwrap_or(&[]);
            let units: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
            String::from_utf16_lossy(&units)
        };
        if data.len() < 24 {
            return None;
        }
        let flags = NOTIFY_ICON_DATA_FLAGS(number(12));
        let guid = data.get(936..952).filter(|_| flags.contains(NIF_GUID)).map_or(0, |g| {
            let (a, b, c) = (u32::from_le_bytes(g[..4].try_into().unwrap()), u16::from_le_bytes([g[4], g[5]]), u16::from_le_bytes([g[6], g[7]]));
            GUID::from_values(a, b, c, g[8..].try_into().unwrap()).to_u128()
        });
        Some(Self {
            kind: u32::from_le_bytes(b[4..8].try_into().unwrap()),
            hwnd: number(4),
            uid: number(8),
            guid,
            callback: flags.contains(NIF_MESSAGE).then(|| number(16)),
            icon: flags.contains(NIF_ICON).then(|| number(20)),
            tip: flags.contains(NIF_TIP).then(|| string(24, 128)),
            hidden: (flags.contains(NIF_STATE) && number(284) & NIS_HIDDEN.0 != 0).then(|| number(280) & NIS_HIDDEN.0 != 0),
            balloon: flags.contains(NIF_INFO) && !string(288, 256).is_empty(),
            version: number(800),
        })
    }
}

fn owner(raw: u32) -> HWND {
    HWND(raw as i32 as isize as *mut _)
}

fn app_name(raw: u32) -> String {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(owner(raw), Some(&mut pid)) };
    process_path(pid).and_then(|p| p.rsplit('\\').next().map(str::to_lowercase)).unwrap_or_default()
}

/// Повертає, чи ми обробили повідомлення.
fn receive(items: &mut Vec<Item>, m: &Message) -> bool {
    let found = items.iter().position(|i| if m.guid != 0 { i.guid == m.guid } else { i.guid == 0 && i.hwnd == m.hwnd && i.uid == m.uid });
    match (NOTIFY_ICON_MESSAGE(m.kind), found) {
        (NIM_DELETE, Some(i)) => {
            items.remove(i);
            return true;
        }
        (NIM_SETVERSION, Some(i)) => {
            items[i].version = m.version;
            return true;
        }
        (NIM_ADD | NIM_MODIFY, _) => {}
        _ => return false,
    }
    let index = found.unwrap_or_else(|| {
        items.push(Item { app: app_name(m.hwnd), ..Default::default() });
        items.len() - 1
    });
    let item = &mut items[index];
    (item.hwnd, item.uid, item.guid) = (m.hwnd, m.uid, m.guid);
    item.callback = m.callback.unwrap_or(item.callback);
    item.hidden = m.hidden.unwrap_or(item.hidden);
    if let Some(tip) = &m.tip {
        item.tip.clone_from(tip);
    }
    // Малюємо одразу: програма може знищити оригінал, щойно ми відповімо.
    if let Some(raw) = m.icon {
        let icon = icons::from_icon(HICON(owner(raw).0), false);
        if icon.is_some() && icon != item.icon {
            item.attention.icon_changed(icon.as_deref().unwrap_or_default(), Instant::now());
            item.icon = icon;
        }
    }
    item.attention.balloon |= m.balloon;
    true
}

// ---------- кліки ----------

#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Press {
    Left,
    Double,
    Right,
}

pub fn press(id: &str, press: Press) {
    let item = {
        let mut items = ITEMS.lock().unwrap();
        let Some(item) = items.iter_mut().find(|i| i.id() == id) else { return };
        let icon = item.icon.clone();
        item.attention.opened(icon.as_deref(), Instant::now());
        item.clone()
    };
    let mut at = POINT::default();
    let mut pid = 0;
    unsafe {
        let _ = GetCursorPos(&mut at);
        GetWindowThreadProcessId(owner(item.hwnd), Some(&mut pid));
        // Без цього права програма не зможе вийти наперед або закрити своє меню кліком повз нього.
        take_foreground_right();
        let _ = AllowSetForegroundWindow(pid);
    }
    let modern = item.version >= 4;
    let post = |event: u32| {
        let (wp, lp) = if modern {
            ((at.y as u16 as usize) << 16 | at.x as u16 as usize, (item.uid << 16 | event) as isize)
        } else {
            (item.uid as usize, event as isize)
        };
        unsafe {
            let _ = PostMessageW(Some(owner(item.hwnd)), item.callback, WPARAM(wp), LPARAM(lp));
        }
    };
    post(WM_MOUSEMOVE);
    match press {
        Press::Left => {
            post(WM_LBUTTONDOWN);
            post(WM_LBUTTONUP);
            if modern {
                post(NIN_SELECT);
            }
        }
        Press::Double => {
            post(WM_LBUTTONDBLCLK);
            post(WM_LBUTTONUP);
        }
        Press::Right => {
            post(WM_RBUTTONDOWN);
            post(WM_RBUTTONUP);
            if modern {
                post(WM_CONTEXTMENU);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(kind: NOTIFY_ICON_MESSAGE, flags: NOTIFY_ICON_DATA_FLAGS) -> Vec<u8> {
        let mut b = vec![0u8; 8 + 956];
        let mut put = |o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
        put(4, kind.0);
        put(8 + 4, 77);
        put(8 + 8, 5);
        put(8 + 12, flags.0);
        put(8 + 16, 0x8001);
        b[8 + 24] = b'H';
        b[8 + 26] = b'i';
        b
    }

    #[test]
    fn message_fields() {
        let m = Message::parse(&raw(NIM_ADD, NIF_TIP | NIF_MESSAGE)).unwrap();
        assert_eq!((m.hwnd, m.uid, m.callback, m.tip.as_deref(), m.icon), (77, 5, Some(0x8001), Some("Hi"), None));
        assert_eq!(Message::parse(&[0; 20]), None);
    }

    #[test]
    fn add_modify_delete() {
        let mut items = Vec::new();
        let send = |items: &mut Vec<Item>, kind, flags| receive(items, &Message::parse(&raw(kind, flags)).unwrap());
        assert!(send(&mut items, NIM_ADD, NIF_TIP | NIF_MESSAGE));
        assert!(send(&mut items, NIM_MODIFY, NOTIFY_ICON_DATA_FLAGS(0)));
        assert_eq!((items.len(), items[0].tip.as_str()), (1, "Hi"));
        assert!(send(&mut items, NIM_DELETE, NOTIFY_ICON_DATA_FLAGS(0)));
        assert!(items.is_empty());
        assert!(!send(&mut items, NIM_DELETE, NOTIFY_ICON_DATA_FLAGS(0)));
    }

    #[test]
    fn attention_follows_icon_changes() {
        let start = Instant::now();
        let mut a = Attention::default();
        a.icon_changed("calm", start);
        assert!(!a.wanted("calm"));
        a.icon_changed("unread", start);
        assert!(a.wanted("unread"));
        // Прочитано деінде.
        a.icon_changed("calm", start);
        assert!(!a.wanted("calm"));
        // Відкрито з трея: ця сама позначка більше не турбує, а наступна зміна означає спокій.
        a.icon_changed("unread", start);
        a.opened(Some("unread"), start);
        assert!(!a.wanted("unread"));
        a.icon_changed("calm2", start + Duration::from_secs(5));
        assert!(!a.wanted("calm2"));
        a.icon_changed("unread", start + Duration::from_secs(100));
        assert!(a.wanted("unread"));
    }
}
