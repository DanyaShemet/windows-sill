//! Пам'ять, процеси й сесії Claude Code всередині WSL.
//! У кожному запущеному дистрибутиві працює один читач: відповідає на запит, а без запитів сам завершується.
//! Зупинений дистрибутив не будимо: перелік дає `wsl --list --running`.

use crate::{sessions::Proc, terminal, util::log};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

const ANSWER: Duration = Duration::from_secs(4);
const IDLE: Duration = Duration::from_secs(10);
const DISTROS: Duration = Duration::from_secs(30);
const TICKS: f64 = 100.0;
const PAGE: u64 = 4096;

/// Мінімум процесів: вбудовані команди оболонки й один `grep` на всі файли відразу.
const SCRIPT: &str = r#"while read -r _; do
echo @mem; cat /proc/meminfo
echo @cpu; head -n 1 /proc/stat
echo @stat; cat /proc/[0-9]*/stat 2>/dev/null
echo @pss; grep -H '^Pss:' /proc/[0-9]*/smaps_rollup 2>/dev/null
echo @cmd; grep -a -H '' /proc/[0-9]*/cmdline 2>/dev/null
echo @files; cat "$HOME"/.claude/sessions/*.json 2>/dev/null
echo; echo @end
done"#;

/// Байти.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    pub total: u64,
    pub free: u64,
    pub available: u64,
    /// Кеш файлів і буфери: Linux віддає їх, коли пам'ять потрібна програмам.
    pub cache: u64,
    pub swap_total: u64,
    pub swap_free: u64,
}

#[derive(Default)]
pub struct Snapshot {
    pub distro: String,
    pub memory: Memory,
    /// Такти простою й загалом від старту системи.
    pub idle: u64,
    pub total: u64,
    pub procs: Vec<Proc>,
    /// Файли сесій Claude Code один за одним.
    pub files: String,
}

struct Reader {
    distro: String,
    child: Child,
    input: ChildStdin,
    output: mpsc::Receiver<String>,
}

impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn wsl() -> Command {
    let mut c = Command::new("wsl.exe");
    c.env("WSL_UTF8", "1").creation_flags(CREATE_NO_WINDOW.0).stderr(Stdio::null());
    c
}

impl Reader {
    fn start(distro: &str) -> std::io::Result<Self> {
        let mut child = wsl().args(["-d", distro, "--exec", "sh", "-c", SCRIPT]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let (Some(input), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else { return Err(std::io::ErrorKind::BrokenPipe.into()) };
        let (send, output) = mpsc::channel();
        thread::spawn(move || {
            let mut from = BufReader::new(stdout);
            let mut text = String::new();
            let mut line = Vec::new();
            while from.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                if line == b"@end\n" {
                    if send.send(std::mem::take(&mut text)).is_err() {
                        break;
                    }
                } else {
                    text.push_str(&String::from_utf8_lossy(&line));
                }
                line.clear();
            }
        });
        Ok(Self { distro: distro.into(), child, input, output })
    }

    fn ask(&mut self) -> Option<Snapshot> {
        self.input.write_all(b"\n").ok()?;
        self.input.flush().ok()?;
        let text = self.output.recv_timeout(ANSWER).ok()?;
        Some(Snapshot { distro: self.distro.clone(), ..parse(&text) })
    }
}

#[derive(Default)]
struct State {
    readers: Vec<Reader>,
    listed: Option<Instant>,
    asked: Option<Instant>,
    watched: bool,
}

static STATE: Mutex<State> = Mutex::new(State { readers: Vec::new(), listed: None, asked: None, watched: false });

/// Доки WSL закривається, новий читач запустив би її знову.
static CLOSING: AtomicBool = AtomicBool::new(false);

fn running() -> Vec<String> {
    let out = wsl().args(["--list", "--running", "--quiet"]).stdin(Stdio::null()).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()).unwrap_or_default()
}

/// Викликати лише тоді, коли віртуальна машина WSL уже працює.
pub fn read() -> Vec<Snapshot> {
    let mut state = STATE.lock().unwrap();
    if state.listed.is_none_or(|t| t.elapsed() > DISTROS) {
        let names = running();
        state.readers.retain(|r| names.contains(&r.distro));
        for name in names {
            if !CLOSING.load(Ordering::Relaxed) && !state.readers.iter().any(|r| r.distro == name) {
                match Reader::start(&name) {
                    Ok(r) => state.readers.push(r),
                    Err(e) => log(format!("WSL is not readable: {e}")),
                }
            }
        }
        state.listed = Some(Instant::now());
    }
    let mut out = Vec::new();
    state.readers.retain_mut(|r| {
        let answer = r.ask();
        let alive = answer.is_some();
        out.extend(answer);
        alive
    });
    state.asked = Some(Instant::now());
    if !std::mem::replace(&mut state.watched, true) {
        thread::spawn(rest);
    }
    out
}

/// Закриває WSL разом з усім, що в ній працює. Читачів не чекає: завислу WSL теж треба закрити.
pub fn shutdown() -> bool {
    CLOSING.store(true, Ordering::Relaxed);
    let done = wsl().arg("--shutdown").stdin(Stdio::null()).stdout(Stdio::null()).status().is_ok_and(|s| s.success());
    CLOSING.store(false, Ordering::Relaxed);
    done
}

/// Свій термінал має лише сам Claude Code, у решти вивід перенаправлений.
const STOP: &str = r#"for p in "$@"; do
t=$(readlink "/proc/$p/fd/1")
case $t in /dev/pts/*) printf %b "$0" > "$t";; esac
done
kill "$@"; sleep 2; kill -9 "$@""#;

/// Просить процеси завершитися, а за дві секунди завершує тих, хто лишився.
pub fn stop(distro: &str, pids: &[u32]) {
    let pids = pids.iter().map(u32::to_string);
    let reset = terminal::RESET.replace('\x1b', r"\0033").replace("\r\n", r"\r\n");
    let _ = wsl().args(["-d", distro, "--exec", "sh", "-c", STOP, &reset]).args(pids).stdin(Stdio::null()).stdout(Stdio::null()).status();
}

/// Прибирає читачів, коли їх перестали питати.
fn rest() {
    loop {
        thread::sleep(IDLE);
        let mut state = STATE.lock().unwrap();
        if state.asked.is_none_or(|t| t.elapsed() >= IDLE) {
            *state = State::default();
            return;
        }
    }
}

/// `/proc/12/назва:решта` у номер процесу й решту.
fn by_pid(line: &str) -> Option<(u32, &str)> {
    let (pid, rest) = line.strip_prefix("/proc/")?.split_once('/')?;
    Some((pid.parse().ok()?, rest.split_once(':')?.1))
}

fn parse(text: &str) -> Snapshot {
    let mut out = Snapshot::default();
    let mut section = "";
    let mut fields: HashMap<&str, u64> = HashMap::new();
    let mut pss: HashMap<u32, u64> = HashMap::new();
    let mut args: HashMap<u32, Vec<String>> = HashMap::new();
    let kb = |v: &str| v.split_whitespace().next().and_then(|n| n.parse::<u64>().ok()).map(|n| n * 1024);
    for line in text.lines() {
        if matches!(line, "@mem" | "@cpu" | "@stat" | "@pss" | "@cmd" | "@files") {
            section = line;
            continue;
        }
        match section {
            "@mem" => {
                if let Some((name, value)) = line.split_once(':') && let Some(bytes) = kb(value) {
                    fields.insert(name, bytes);
                }
            }
            "@cpu" => {
                let ticks: Vec<u64> = line.split_whitespace().skip(1).filter_map(|n| n.parse().ok()).collect();
                // Гостьовий час (останні два поля) уже входить у звичайний.
                out.total = ticks.iter().take(8).sum();
                out.idle = ticks.iter().skip(3).take(2).sum();
            }
            "@stat" => out.procs.extend(stat(line)),
            "@pss" => {
                if let Some((pid, value)) = by_pid(line) && let Some(bytes) = value.strip_prefix("Pss:").and_then(kb) {
                    pss.insert(pid, bytes);
                }
            }
            "@cmd" => {
                // Аргумент із переносом рядка продовжується наступним рядком, для розпізнавання вистачає першого.
                if let Some((pid, value)) = by_pid(line) {
                    args.entry(pid).or_insert_with(|| value.split('\0').filter(|a| !a.is_empty()).map(Into::into).collect());
                }
            }
            "@files" => {
                out.files.push_str(line);
                out.files.push('\n');
            }
            _ => {}
        }
    }
    for p in &mut out.procs {
        p.memory = pss.get(&p.pid).copied().unwrap_or(p.memory);
        p.args = args.remove(&p.pid).unwrap_or_default();
    }
    let get = |name| fields.get(name).copied().unwrap_or(0);
    out.memory = Memory {
        total: get("MemTotal"),
        free: get("MemFree"),
        available: get("MemAvailable"),
        // Спільна пам'ять рахується в Cached, але віддати її Linux не може.
        cache: (get("Buffers") + get("Cached") + get("SReclaimable")).saturating_sub(get("Shmem")),
        swap_total: get("SwapTotal"),
        swap_free: get("SwapFree"),
    };
    out
}

/// Рядок `/proc/<pid>/stat`. Назва в дужках може містити пробіли й дужки.
fn stat(line: &str) -> Option<Proc> {
    let (head, tail) = line.rsplit_once(')')?;
    let (pid, name) = head.split_once('(')?;
    let f: Vec<&str> = tail.split_whitespace().collect();
    let number = |i: usize| f.get(i)?.parse::<u64>().ok();
    Some(Proc {
        pid: pid.trim().parse().ok()?,
        parent: number(1)? as u32,
        name: name.into(),
        start: f.get(19)?.to_string(),
        time: (number(11)? + number(12)?) as f64 / TICKS,
        memory: number(21)? * PAGE,
        args: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_is_parsed() {
        let text = "@mem\nMemTotal: 1000 kB\nMemFree: 300 kB\nMemAvailable: 700 kB\nBuffers: 50 kB\nCached: 400 kB\nSReclaimable: 20 kB\nShmem: 70 kB\nSwapTotal: 80 kB\nSwapFree: 60 kB\n\
            @cpu\ncpu  10 0 20 60 10 0 0 0 5 5\n\
            @stat\n42 (a) b) S 7 0 0 0 0 0 0 0 0 0 150 50 0 0 20 0 1 0 3277 9 3 0\n\
            @pss\n/proc/42/smaps_rollup:Pss:                 5 kB\n\
            @cmd\n/proc/42/cmdline:node\0/x/server.js\0\n/proc/42/cmdline:second line\n\
            @files\n{\"pid\":42}\n\n";
        let s = parse(text);
        let k = 1024;
        assert_eq!(s.memory, Memory { total: 1000 * k, free: 300 * k, available: 700 * k, cache: 400 * k, swap_total: 80 * k, swap_free: 60 * k });
        assert_eq!((s.idle, s.total), (70, 100));
        assert_eq!(s.procs, [Proc { pid: 42, parent: 7, name: "a) b".into(), start: "3277".into(), time: 2.0, memory: 5 * k, args: vec!["node".into(), "/x/server.js".into()] }]);
        assert!(s.files.contains("{\"pid\":42}"));
    }

    #[test]
    fn memory_without_pss_is_resident_pages() {
        assert_eq!(stat("1 (init) S 0 0 0 0 0 0 0 0 0 0 1 1 0 0 20 0 1 0 5 9 2 0").unwrap().memory, 2 * PAGE);
    }
}
