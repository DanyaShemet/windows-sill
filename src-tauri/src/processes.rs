//! Що саме навантажує комп'ютер: процесор і пам'ять за програмами. Читається на вимогу, доки список видно.

use crate::{
    gpu,
    tasks,
    util::{log, process_path},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::Path,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use windows::{
    Wdk::System::SystemInformation::*,
    Win32::{Foundation::*, System::Com::*},
};

const SHOWN: usize = 10;
/// За довшу перерву вийшло б середнє за час, коли ніхто не дивився.
const FRESH: Duration = Duration::from_secs(5);
const FIRST_SAMPLE: Duration = Duration::from_millis(500);

/// Назва й іконка за файлом програми.
type Known = HashMap<String, (String, Option<String>)>;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Order {
    Cpu,
    Memory,
    Video,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Usage {
    id: String,
    name: String,
    icon: Option<String>,
    /// Відсоток від усіх ядер.
    cpu: f64,
    /// Байти, які програма ні з ким не ділить: те саме показує диспетчер завдань. Для `Video` відеопам'ять.
    memory: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Top {
    apps: Vec<Usage>,
    /// Пам'ять програм, що не потрапили до списку.
    others: u64,
    video: Option<gpu::Memory>,
}

/// Початок SYSTEM_PROCESS_INFORMATION. В офіційному описі ці поля сховані за Reserved.
#[repr(C)]
struct Raw {
    next: u32,
    _threads: u32,
    private_memory: i64,
    _faults: [u32; 2],
    _cycles: u64,
    created: i64,
    user: i64,
    kernel: i64,
    name: UNICODE_STRING,
    _priority: i32,
    pid: usize,
    parent: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
    pub created: i64,
    /// Одиниці по 100 нс.
    pub time: i64,
    pub memory: u64,
}

pub struct Sample {
    at: Instant,
    pub list: Vec<Process>,
}

pub fn sample() -> Option<Sample> {
    // Вирівнювання на 8 байтів, потрібне записам.
    let mut buf: Vec<u64> = vec![0; 64 * 1024];
    loop {
        let mut needed = 0;
        let status = unsafe { NtQuerySystemInformation(SystemProcessInformation, buf.as_mut_ptr() as *mut _, (buf.len() * 8) as u32, &mut needed) };
        if status == STATUS_INFO_LENGTH_MISMATCH {
            // Запас: між двома викликами можуть з'явитися нові процеси.
            buf.resize(needed as usize / 8 + 8 * 1024, 0);
            continue;
        }
        if status.is_err() {
            log(format!("processes are not available: {status:?}"));
            return None;
        }
        break;
    }
    let at = Instant::now();
    let mut list = Vec::new();
    let mut offset = 0;
    loop {
        let raw = unsafe { &*((buf.as_ptr() as *const u8).add(offset) as *const Raw) };
        // Нульовий процес рахує простій.
        if raw.pid != 0 {
            let name = if raw.name.Buffer.is_null() { String::new() } else { String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(raw.name.Buffer.0, raw.name.Length as usize / 2) }) };
            list.push(Process { pid: raw.pid as u32, parent: raw.parent as u32, name, created: raw.created, time: raw.user + raw.kernel, memory: raw.private_memory as u64 });
        }
        if raw.next == 0 {
            break;
        }
        offset += raw.next as usize;
    }
    Some(Sample { at, list })
}

/// Процеси WebView2 належать програмі, яка їх запустила.
fn owner<'a>(process: &'a Process, by_pid: &HashMap<u32, &'a Process>) -> &'a Process {
    let mut p = process;
    while p.name.eq_ignore_ascii_case("msedgewebview2.exe") {
        // Номер завершеного батька Windows могла віддати новішому процесу.
        match by_pid.get(&p.parent).filter(|parent| parent.created <= p.created && parent.pid != p.pid) {
            Some(parent) => p = parent,
            None => break,
        }
    }
    p
}

/// Файл програми, а без нього назва процесу. Системні служби свій шлях не показують, тому шукаємо їх у System32.
fn file(p: &Process) -> String {
    let system = || {
        let path = Path::new(&std::env::var_os("SystemRoot")?).join("System32").join(&p.name);
        path.is_file().then(|| path.to_string_lossy().into_owned())
    };
    // Різні процеси тієї самої програми пишуть шлях різним регістром.
    process_path(p.pid).or_else(system).map_or_else(|| p.name.clone(), |path| path.to_lowercase())
}

/// Сума за програмами: файл, частка процесора, пам'ять.
fn group(before: &[Process], now: &[Process], elapsed: Duration, cores: usize, key: impl Fn(&Process) -> String) -> Vec<(String, f64, u64)> {
    let old: HashMap<(u32, i64), i64> = before.iter().map(|p| ((p.pid, p.created), p.time)).collect();
    let by_pid: HashMap<u32, &Process> = now.iter().map(|p| (p.pid, p)).collect();
    let whole = elapsed.as_nanos() as f64 / 100.0 * cores as f64;
    let mut out: HashMap<String, (f64, u64)> = HashMap::new();
    for p in now {
        // Новий процес увесь свій час витратив після попереднього вимірювання.
        let spent = p.time - old.get(&(p.pid, p.created)).copied().unwrap_or(0);
        let sum = out.entry(key(owner(p, &by_pid))).or_default();
        sum.0 += spent.max(0) as f64 / whole * 100.0;
        sum.1 += p.memory;
    }
    out.into_iter().map(|(id, (cpu, memory))| (id, cpu, memory)).collect()
}

pub fn top(order: Order) -> Top {
    static LAST: Mutex<Option<Sample>> = Mutex::new(None);
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    let before = match last.take().filter(|s| s.at.elapsed() < FRESH) {
        Some(s) => s,
        None => {
            let Some(s) = sample() else { return Top::default() };
            thread::sleep(FIRST_SAMPLE);
            s
        }
    };
    let Some(mut now) = sample() else { return Top::default() };
    if order == Order::Video {
        let video = gpu::by_process();
        for p in &mut now.list {
            p.memory = video.get(&p.pid).copied().unwrap_or(0);
        }
    }
    let cores = thread::available_parallelism().map_or(1, |n| n.get());
    let files: HashMap<u32, String> = now.list.iter().map(|p| (p.pid, file(p))).collect();
    let mut apps = group(&before.list, &now.list, now.at - before.at, cores, |p| files[&p.pid].clone());
    *last = Some(now);
    drop(last);
    apps.sort_by(|a, b| match order {
        Order::Cpu => b.1.total_cmp(&a.1),
        Order::Memory | Order::Video => b.2.cmp(&a.2),
    });
    if order == Order::Video {
        apps.retain(|a| a.2 > 0);
    }
    let others = apps.iter().skip(SHOWN).map(|a| a.2).sum();
    apps.truncate(SHOWN);

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut known = KNOWN.lock().unwrap();
    let known = known.get_or_insert_default();
    let apps = apps
        .into_iter()
        .map(|(id, cpu, memory)| {
            let (name, icon) = known.entry(id.clone()).or_insert_with(|| if Path::new(&id).is_absolute() { tasks::describe(&id) } else { (id.clone(), None) }).clone();
            Usage { id, name, icon, cpu, memory }
        })
        .collect();
    Top { apps, others, video: if order == Order::Video { gpu::memory() } else { None } }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, parent: u32, name: &str, created: i64, time: i64, memory: u64) -> Process {
        Process { pid, parent, name: name.into(), created, time, memory }
    }

    fn sum(before: &[Process], now: &[Process]) -> Vec<(String, f64, u64)> {
        // Одна секунда на двох ядрах: 20 млн одиниць.
        let mut out = group(before, now, Duration::from_secs(1), 2, |p| p.name.clone());
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    #[test]
    fn webview_counts_for_its_app() {
        let before = [process(1, 0, "app.exe", 1, 0, 0), process(2, 1, "msedgewebview2.exe", 2, 0, 0), process(3, 2, "msedgewebview2.exe", 3, 0, 0)];
        let now = [process(1, 0, "app.exe", 1, 2_000_000, 10), process(2, 1, "msedgewebview2.exe", 2, 2_000_000, 20), process(3, 2, "msedgewebview2.exe", 3, 6_000_000, 30)];
        assert_eq!(sum(&before, &now), [("app.exe".into(), 50.0, 60)]);
    }

    #[test]
    fn reused_number_is_another_process() {
        let before = [process(5, 0, "old.exe", 1, 9_000_000, 0)];
        let now = [process(5, 0, "new.exe", 7, 2_000_000, 1), process(6, 5, "msedgewebview2.exe", 3, 0, 4)];
        assert_eq!(sum(&before, &now), [("msedgewebview2.exe".into(), 0.0, 4), ("new.exe".into(), 10.0, 1)]);
    }

    #[test]
    fn windows_lists_this_process() {
        let list = sample().unwrap().list;
        let me = list.iter().find(|p| p.pid == std::process::id()).unwrap();
        assert!(me.memory > 0 && me.created > 0 && me.name.ends_with(".exe"));
    }
}
