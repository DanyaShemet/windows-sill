//! «Developer tools» монітора ресурсів: докладна пам'ять Windows, WSL і сесії Claude Code.
//! Нічого не вимірює саме: лише відповідає вікну чи віджету, доки їх видно.

use crate::{
    linux::{self, Memory},
    processes::{self, Process},
    sessions::{self, Proc, Session},
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use windows::{
    Wdk::System::{SystemInformation::*, Threading::*},
    Win32::{
        Foundation::*,
        System::{Performance::*, ProcessStatus::*, Threading::*},
        UI::{Shell::CommandLineToArgvW, WindowsAndMessaging::*},
    },
    core::*,
};

/// За довшу перерву вийшло б середнє за час, коли ніхто не дивився.
const FRESH: Duration = Duration::from_secs(15);

/// Байти.
#[derive(Clone, Debug, Serialize)]
pub struct Detail {
    total: u64,
    available: u64,
    /// Файли, які Windows тримає про запас. Входять у `available`, щойно пам'ять комусь потрібна.
    cached: u64,
    compressed: Option<u64>,
    committed: u64,
    commit_limit: u64,
    page_file: Option<PageFile>,
    /// Найзавантаженіший вузол відеокарти, відсоток.
    gpu: Option<f64>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct PageFile {
    used: u64,
    total: u64,
}

pub fn detail() -> Option<Detail> {
    let mut p = PERFORMANCE_INFORMATION::default();
    unsafe { GetPerformanceInfo(&mut p, size_of::<PERFORMANCE_INFORMATION>() as u32).ok()? };
    let bytes = |pages: usize| pages as u64 * p.PageSize as u64;
    let compressed = processes::sample().and_then(|s| s.list.iter().find(|p| p.name == "Memory Compression").map(|p| p.memory));
    Some(Detail {
        total: bytes(p.PhysicalTotal),
        available: bytes(p.PhysicalAvailable),
        cached: bytes(p.SystemCache),
        compressed,
        committed: bytes(p.CommitTotal),
        commit_limit: bytes(p.CommitLimit),
        page_file: page_file(p.PageSize as u64),
        gpu: gpu(),
    })
}

/// SYSTEM_PAGEFILE_INFORMATION, у сторінках.
#[repr(C)]
struct RawPageFile {
    next: u32,
    total: u32,
    used: u32,
    _peak: u32,
    _name: UNICODE_STRING,
}

fn page_file(page: u64) -> Option<PageFile> {
    const PAGE_FILES: SYSTEM_INFORMATION_CLASS = SYSTEM_INFORMATION_CLASS(18);
    let mut buf = vec![0u64; 512];
    let mut len = 0;
    unsafe { NtQuerySystemInformation(PAGE_FILES, buf.as_mut_ptr() as *mut _, (buf.len() * 8) as u32, &mut len) }.ok().ok()?;
    let mut out = PageFile { used: 0, total: 0 };
    let mut offset = 0;
    // Без файлу підкачки відповідь порожня.
    if len == 0 {
        return Some(out);
    }
    loop {
        let raw = unsafe { &*((buf.as_ptr() as *const u8).add(offset) as *const RawPageFile) };
        out.used += raw.used as u64 * page;
        out.total += raw.total as u64 * page;
        if raw.next == 0 {
            break;
        }
        offset += raw.next as usize;
    }
    Some(out)
}

/// Лічильники, з яких бере дані й диспетчер завдань. Перший виклик лише починає відлік.
fn gpu() -> Option<f64> {
    static COUNTER: Mutex<Option<(isize, isize)>> = Mutex::new(None);
    let mut open = COUNTER.lock().unwrap();
    unsafe {
        let (query, counter) = match *open {
            Some((q, c)) => (PDH_HQUERY(q as *mut _), PDH_HCOUNTER(c as *mut _)),
            None => {
                let (mut q, mut c) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
                if PdhOpenQueryW(None, 0, &mut q) != 0 {
                    return None;
                }
                if PdhAddEnglishCounterW(q, w!("\\GPU Engine(*)\\Utilization Percentage"), 0, &mut c) != 0 {
                    PdhCloseQuery(q);
                    return None;
                }
                *open = Some((q.0 as isize, c.0 as isize));
                (q, c)
            }
        };
        if PdhCollectQueryData(query) != 0 {
            return None;
        }
        let (mut size, mut count) = (0, 0);
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u64; size as usize / 8 + 1];
        let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) != 0 {
            return None;
        }
        let mut engines: HashMap<String, f64> = HashMap::new();
        for item in std::slice::from_raw_parts(items, count as usize) {
            // pid_12_luid_…_eng_0_engtype_3D: один вузол ділять кілька програм.
            let name = item.szName.to_string().unwrap_or_default();
            if let Some(at) = name.find("luid") {
                *engines.entry(name[at..].into()).or_default() += item.FmtValue.Anonymous.doubleValue;
            }
        }
        engines.into_values().reduce(f64::max).map(|v| v.min(100.0))
    }
}

// ---------- WSL ----------

#[derive(Clone, Debug, Serialize)]
pub struct Wsl {
    /// Скільки пам'яті комп'ютера займає віртуальна машина. Це не те саме, що пам'ять усередині Linux.
    host: u64,
    distros: Vec<String>,
    linux: Option<Linux>,
    config: Config,
}

#[derive(Clone, Debug, Serialize)]
pub struct Linux {
    total: u64,
    used: u64,
    cache: u64,
    free: u64,
    available: u64,
    swap_used: u64,
    swap_total: u64,
    /// Відсоток від процесорів, виділених WSL.
    cpu: Option<f64>,
}

/// Рядки з `.wslconfig` як є. `None`: діє типове значення Windows.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Config {
    memory: Option<String>,
    swap: Option<String>,
    reclaim: Option<String>,
}

fn config(text: &str) -> Config {
    let mut out = Config::default();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default();
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = Some(value.trim().to_string());
        match key.trim().to_lowercase().as_str() {
            "memory" => out.memory = value,
            "swap" => out.swap = value,
            "automemoryreclaim" => out.reclaim = value,
            _ => {}
        }
    }
    out
}

fn home() -> PathBuf {
    env::var_os("USERPROFILE").unwrap_or_default().into()
}

fn vm(list: &[Process]) -> Option<u64> {
    list.iter().find(|p| p.name.eq_ignore_ascii_case("vmmemWSL") || p.name.eq_ignore_ascii_case("vmmem")).map(|p| p.memory)
}

// ---------- разом ----------

#[derive(Clone, Debug, Serialize)]
pub struct State {
    /// `None`: WSL не працює.
    wsl: Option<Wsl>,
    sessions: Vec<Session>,
}

#[derive(Default)]
struct Before {
    at: Option<Instant>,
    /// Секунди процесора за місцем, номером і стартом процесу.
    times: HashMap<(String, u32, String), f64>,
    /// Такти простою й загалом.
    linux: Option<(u64, u64)>,
}

fn args(pid: u32) -> Vec<String> {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return Vec::new() };
        let mut buf = vec![0u64; 8 * 1024];
        let read = NtQueryInformationProcess(process, ProcessCommandLineInformation, buf.as_mut_ptr() as *mut _, (buf.len() * 8) as u32, &mut 0).is_ok();
        let _ = CloseHandle(process);
        let line = &*(buf.as_ptr() as *const UNICODE_STRING);
        if !read || line.Length == 0 {
            return Vec::new();
        }
        let text = HSTRING::from_wide(std::slice::from_raw_parts(line.Buffer.0, line.Length as usize / 2));
        let mut n = 0;
        let list = CommandLineToArgvW(&text, &mut n);
        if list.is_null() {
            return Vec::new();
        }
        let out = std::slice::from_raw_parts(list, n as usize).iter().map(|a| a.to_string().unwrap_or_default()).collect();
        let _ = LocalFree(Some(HLOCAL(list as *mut _)));
        out
    }
}

/// Процеси Windows. Аргументи потрібні лише нащадкам Claude Code, у решти їх не читаємо.
fn windows(list: &[Process]) -> Vec<Proc> {
    let by_pid: HashMap<u32, &Process> = list.iter().map(|p| (p.pid, p)).collect();
    let is_claude = |p: &Process| p.name.eq_ignore_ascii_case("claude.exe");
    let parent = |p: &Process| by_pid.get(&p.parent).copied().filter(|up| up.pid != p.pid && up.created <= p.created);
    let inside = |p: &Process| std::iter::successors(Some(p), |p| parent(p)).take(32).any(is_claude);
    list.iter()
        .filter(|p| inside(p))
        .map(|p| Proc {
            pid: p.pid,
            parent: p.parent,
            name: p.name.strip_suffix(".exe").unwrap_or(&p.name).into(),
            start: p.created.to_string(),
            time: p.time as f64 / 1e7,
            memory: p.memory,
            args: args(p.pid),
        })
        .collect()
}

fn session_files() -> String {
    let files = fs::read_dir(home().join(".claude").join("sessions")).into_iter().flatten().flatten().map(|f| f.path());
    files.filter(|p| p.extension().is_some_and(|e| e == "json")).filter_map(|p| fs::read_to_string(p).ok()).collect::<Vec<_>>().join("\n")
}

pub fn read() -> Option<State> {
    static BEFORE: Mutex<Option<Before>> = Mutex::new(None);
    let mut before = BEFORE.lock().unwrap();
    let old = before.take().filter(|b| b.at.is_some_and(|t| t.elapsed() < FRESH)).unwrap_or_default();
    let list = processes::sample()?.list;
    let vm = vm(&list);
    let linux = if vm.is_some() { linux::read() } else { Vec::new() };
    let at = Instant::now();
    let whole = old.at.map(|t| (at - t).as_secs_f64() * thread::available_parallelism().map_or(1, |n| n.get()) as f64);
    let mut now = Before { at: Some(at), ..Default::default() };

    let mut all = Vec::new();
    let mut add = |place: Option<&str>, files: &str, procs: &[Proc]| {
        let key = |p: &Proc| (place.unwrap_or_default().to_string(), p.pid, p.start.clone());
        all.extend(sessions::group(place, files, procs, |p| Some((p.time - old.times.get(&key(p)).copied().unwrap_or(0.0)).max(0.0) / whole? * 100.0)));
        now.times.extend(procs.iter().map(|p| (key(p), p.time)));
    };
    add(None, &session_files(), &windows(&list));
    for s in &linux {
        add(Some(&s.distro), &s.files, &s.procs);
    }

    // Ядро й пам'ять у всіх дистрибутивів спільні.
    let first = linux.first();
    now.linux = first.map(|s| (s.idle, s.total));
    let cpu = old.linux.zip(now.linux).filter(|(a, b)| b.1 > a.1 && b.0 >= a.0).map(|(a, b)| 100.0 - (b.0 - a.0) as f64 / (b.1 - a.1) as f64 * 100.0);
    let wsl = vm.map(|host| Wsl {
        host,
        distros: linux.iter().map(|s| s.distro.clone()).collect(),
        linux: first.map(|s| inside(&s.memory, cpu)),
        config: config(&fs::read_to_string(home().join(".wslconfig")).unwrap_or_default()),
    });
    all.sort_by_key(|s| std::cmp::Reverse(s.memory()));
    *before = Some(now);
    Some(State { wsl, sessions: all })
}

fn inside(m: &Memory, cpu: Option<f64>) -> Linux {
    Linux {
        total: m.total,
        used: m.total.saturating_sub(m.free + m.cache),
        cache: m.cache,
        free: m.free,
        available: m.available,
        swap_used: m.swap_total.saturating_sub(m.swap_free),
        swap_total: m.swap_total,
        cpu,
    }
}

// ---------- полегшити роботу ----------

/// Процеси, вікна яких видно на екрані.
fn with_windows() -> HashSet<u32> {
    extern "system" fn add(h: HWND, out: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                (*(out.0 as *mut HashSet<u32>)).insert(pid);
            }
        }
        true.into()
    }
    let mut out = HashSet::new();
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&raw mut out as isize));
    }
    out
}

/// Що завершувати у Windows. Програму з вікном, яку відкрив агент, не чіпаємо: у ній може бути незбережене. Sill теж.
/// Без такого процесу в списку його нащадки до сесії вже не належать.
fn stoppable(mut procs: Vec<Proc>, shown: &HashSet<u32>, files: &str) -> Vec<u32> {
    procs.retain(|p| p.name.eq_ignore_ascii_case("claude") || !(shown.contains(&p.pid) || p.name.eq_ignore_ascii_case("sill")));
    sessions::group(None, files, &procs, |_| None).iter().flat_map(|s| s.pids().to_vec()).collect()
}

/// Завершує всі сесії Claude Code. Розмови лишаються на диску, їх відкриває `claude --resume`.
pub fn stop_sessions() {
    let Some(list) = processes::sample().map(|s| s.list) else { return };
    // Спершу Windows: WSL може відповідати довго.
    for pid in stoppable(windows(&list), &with_windows(), &session_files()) {
        unsafe {
            if let Ok(process) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(process, 1);
                let _ = CloseHandle(process);
            }
        }
    }
    if vm(&list).is_none() {
        return;
    }
    for s in linux::read() {
        let pids: Vec<u32> = sessions::group(Some(&s.distro), &s.files, &s.procs, |_| None).iter().flat_map(|s| s.pids().to_vec()).collect();
        if !pids.is_empty() {
            linux::stop(&s.distro, &pids);
        }
    }
}

// ---------- Orca ----------

/// Робочі теки, якими керує Orca. Порожньо, якщо її немає або вона не запущена.
pub fn worktrees() -> Vec<Worktree> {
    let out = Command::new("orca").args(["worktree", "ps", "--json"]).stdin(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).output();
    let answer: Option<serde_json::Value> = out.ok().and_then(|o| serde_json::from_slice(&o.stdout).ok());
    let list = answer.as_ref().and_then(|a| a["result"]["worktrees"].as_array()).cloned().unwrap_or_default();
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    list.iter().map(|w| Worktree { path: text(&w["path"]), repo: text(&w["repo"]), name: text(&w["displayName"]) }).collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct Worktree {
    path: String,
    repo: String,
    name: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_is_read_from_any_section() {
        let text = "[wsl2]\r\nmemory=16GB # half\r\n#swap=1GB\r\n[experimental]\r\nautoMemoryReclaim = gradual\r\n";
        assert_eq!(config(text), Config { memory: Some("16GB".into()), swap: None, reclaim: Some("gradual".into()) });
    }

    #[test]
    fn stopping_spares_apps_with_windows() {
        let proc = |pid: u32, parent: u32, name: &str| Proc { pid, parent, name: name.into(), start: pid.to_string(), ..Default::default() };
        let procs = vec![proc(1, 0, "claude"), proc(2, 1, "node"), proc(3, 1, "editor"), proc(4, 3, "helper"), proc(5, 1, "sill"), proc(6, 5, "msedgewebview2"), proc(9, 0, "claude")];
        assert_eq!(stoppable(procs, &HashSet::from([1, 3]), r#"{"pid":1,"procStart":"1"}"#), [1, 2]);
    }

    #[test]
    fn windows_answers() {
        let d = detail().unwrap();
        assert!(d.total > d.available && d.commit_limit >= d.committed);
        assert_eq!(args(std::process::id()).first().map(|a| a.contains("sill")), Some(true));
    }
}
