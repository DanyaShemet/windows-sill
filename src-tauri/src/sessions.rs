//! Сесії Claude Code з усіма їхніми процесами. Правила однакові для Windows і Linux.
//! З файлу сесії беремо лише номер процесу, теку, час і стан. Аргументи процесів далі цього файлу не йдуть.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Процес будь-якої з двох систем.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub parent: u32,
    /// Без `.exe`.
    pub name: String,
    /// Разом із номером однозначно називає процес.
    pub start: String,
    /// Секунди процесора від старту.
    pub time: f64,
    pub memory: u64,
    pub args: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    pid: u32,
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    cwd: String,
    started_at: Option<f64>,
    #[serde(default)]
    proc_start: String,
    status: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Agent,
    Mcp,
    Browser,
    Test,
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Part {
    kind: Kind,
    name: String,
    /// Для MCP кількість серверів, для решти кількість процесів.
    count: usize,
    cpu: Option<f64>,
    memory: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Session {
    id: String,
    /// Дистрибутив WSL, а для Windows порожньо.
    place: Option<String>,
    path: String,
    /// Мілісекунди від 1970 року.
    started: Option<f64>,
    /// Що повідомляє сам Claude Code, наприклад `busy` чи `idle`.
    status: Option<String>,
    /// Відсоток від усіх ядер. Потребує двох вимірювань.
    cpu: Option<f64>,
    memory: u64,
    parts: Vec<Part>,
    #[serde(skip)]
    pids: Vec<u32>,
}

impl Session {
    pub fn memory(&self) -> u64 {
        self.memory
    }

    /// Сам Claude Code, далі все, що він запустив.
    pub fn pids(&self) -> &[u32] {
        &self.pids
    }
}

fn is_claude(p: &Proc) -> bool {
    p.name.eq_ignore_ascii_case("claude")
}

fn is_shell(p: &Proc) -> bool {
    ["sh", "bash", "zsh", "fish", "dash", "cmd", "powershell", "pwsh", "conhost"].contains(&p.name.to_lowercase().as_str())
}

const RUNTIMES: [&str; 10] = ["node", "python", "python3", "bun", "deno", "uv", "uvx", "npx", "npm", "docker"];

fn base(path: &str) -> &str {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    [".exe", ".js", ".mjs", ".cjs", ".ts", ".py"].iter().find_map(|e| file.strip_suffix(e)).unwrap_or(file)
}

fn is_runtime(program: &str) -> bool {
    RUNTIMES.contains(&program) || program.starts_with("python3.")
}

/// Аргументи, що можуть назвати сервер. Адреси й `ключ=значення` можуть містити секрети.
fn words(p: &Proc) -> impl Iterator<Item = &str> {
    p.args.iter().skip(1).map(String::as_str).filter(|a| !a.starts_with('-') && !a.contains('=') && !a.contains("://") && !a.contains(' '))
}

/// Назва пакета або файлу, у якій є «mcp». `direct`: запущено самою сесією, а не командою в оболонці, де це може бути й `grep mcp`.
fn mcp_word(p: &Proc, direct: bool) -> Option<String> {
    let program = base(p.args.first().map_or(p.name.as_str(), String::as_str)).to_lowercase();
    let has = |s: &str| s.to_lowercase().contains("mcp");
    if has(&program) {
        return Some(program);
    }
    if !is_runtime(&program) {
        return (direct && words(p).next().is_some_and(|w| w == "mcp")).then_some(program);
    }
    let word = words(p).take(6).find(|w| has(w))?;
    let inside = word.replace('\\', "/");
    if let Some((_, package)) = inside.rsplit_once("node_modules/") {
        let mut parts = package.split('/');
        let first = parts.next()?;
        let name = if first.starts_with('@') { format!("{first}/{}", parts.next()?) } else { first.into() };
        if has(&name) {
            return Some(name);
        }
    }
    if let Some(package) = word.strip_prefix('@') {
        // Версію після другої @ відкидаємо.
        return Some(format!("@{}", package.split('@').next()?));
    }
    let file = base(word);
    if has(file) { Some(file.split('@').next()?.into()) } else { inside.split('/').rev().find(|s| has(s)).map(Into::into) }
}

/// Без «mcp» у назві: сервером вважаємо прямого нащадка сесії, бо свої команди Claude Code запускає через оболонку.
fn server_name(p: &Proc) -> String {
    let program = base(p.args.first().map_or(p.name.as_str(), String::as_str));
    if is_runtime(&program.to_lowercase()) { words(p).next().map_or(program, base).into() } else { program.into() }
}

fn is_browser(p: &Proc) -> bool {
    let name = p.name.to_lowercase();
    // WebView2 є частиною своєї програми.
    name != "msedgewebview2" && ["chrome", "chromium", "headless_shell", "msedge", "firefox", "webkit"].iter().any(|b| name.starts_with(b))
}

fn test_name(p: &Proc) -> Option<&'static str> {
    let tool = |name: &str| p.args.iter().take(4).any(|a| base(a) == name || a.replace('\\', "/").contains(&format!("node_modules/{name}/")));
    if tool("playwright") || tool("@playwright/test") {
        return Some("playwright");
    }
    ["vitest", "jest", "cypress", "pytest"].into_iter().find(|t| tool(t))
}

/// `chain`: процес і його предки до сесії, без неї самої. Повертає ще й процес, з якого починається сервер.
fn classify(chain: &[&Proc]) -> (Kind, String, u32) {
    let Some(own) = chain.first() else { return (Kind::Agent, "claude".into(), 0) };
    if let Some(b) = chain.iter().rev().find(|p| is_browser(p)) {
        return (Kind::Browser, b.name.clone(), b.pid);
    }
    if let Some((name, p)) = chain.iter().find_map(|p| Some((test_name(p)?, p))) {
        return (Kind::Test, name.into(), p.pid);
    }
    let top = chain[chain.len() - 1];
    // Назву дає найвищий процес: npx і запущений ним node є одним сервером.
    if let Some(name) = chain.iter().rev().find_map(|p| mcp_word(p, !is_shell(top))) {
        return (Kind::Mcp, name, top.pid);
    }
    if is_claude(own) {
        return (Kind::Agent, "claude".into(), 0);
    }
    if is_shell(top) || is_claude(top) || ["git", "rg", "ripgrep"].contains(&top.name.as_str()) {
        return (Kind::Other, own.name.clone(), own.pid);
    }
    (Kind::Mcp, server_name(top), top.pid)
}

/// Процеси або сервери, процесор, пам'ять.
type Sum = (Vec<u32>, Option<f64>, u64);

/// Живі сесії. `files`: вміст файлів сесій підряд. `cpu`: частка процесора за час від попереднього вимірювання.
pub fn group(place: Option<&str>, files: &str, procs: &[Proc], cpu: impl Fn(&Proc) -> Option<f64>) -> Vec<Session> {
    let by_pid: HashMap<u32, &Proc> = procs.iter().map(|p| (p.pid, p)).collect();
    let mut found: Vec<File> = serde_json::Deserializer::from_str(files).into_iter::<File>().map_while(Result::ok).collect();
    // Файл завершеної сесії лишається, а її номер могла отримати інша програма.
    found.retain(|f| by_pid.get(&f.pid).is_some_and(|p| p.start == f.proc_start));
    let parent = |p: &Proc| by_pid.get(&p.parent).copied().filter(|up| up.pid != p.pid);
    let mut parts: HashMap<u32, HashMap<(Kind, String), Sum>> = HashMap::new();
    let mut pids: HashMap<u32, Vec<u32>> = HashMap::new();
    for p in procs {
        let mut chain = Vec::new();
        let mut at = Some(p);
        // Обмеження на випадок кола з повторно виданих номерів.
        while let Some(q) = at.filter(|_| chain.len() < 32) {
            if found.iter().any(|f| f.pid == q.pid) {
                pids.entry(q.pid).or_default().push(p.pid);
                let (kind, name, from) = classify(&chain);
                let sum = parts.entry(q.pid).or_default().entry((kind, name)).or_default();
                let one = if kind == Kind::Mcp { from } else { p.pid };
                if !sum.0.contains(&one) {
                    sum.0.push(one);
                }
                if let Some(c) = cpu(p) {
                    *sum.1.get_or_insert(0.0) += c;
                }
                sum.2 += p.memory;
                break;
            }
            chain.push(q);
            at = parent(q);
        }
    }
    found
        .into_iter()
        .map(|f| {
            let mut mine: Vec<Part> = parts.remove(&f.pid).unwrap_or_default().into_iter().map(|((kind, name), (pids, cpu, memory))| Part { kind, name, count: pids.len(), cpu, memory }).collect();
            mine.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.memory.cmp(&a.memory)).then_with(|| a.name.cmp(&b.name)));
            let used: Vec<f64> = mine.iter().filter_map(|p| p.cpu).collect();
            Session {
                id: format!("{}:{}:{}", place.unwrap_or_default(), f.pid, f.session_id),
                place: place.map(Into::into),
                path: f.cwd,
                started: f.started_at,
                status: f.status,
                cpu: (!used.is_empty()).then(|| used.iter().sum()),
                memory: mine.iter().map(|p| p.memory).sum(),
                parts: mine,
                pids: {
                    let mut all = pids.remove(&f.pid).unwrap_or_default();
                    all.sort_by_key(|p| *p != f.pid);
                    all
                },
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, parent: u32, args: &[&str], memory: u64) -> Proc {
        Proc { pid, parent, name: base(args[0]).into(), start: pid.to_string(), time: 0.0, memory, args: args.iter().map(|a| a.to_string()).collect() }
    }

    fn names(s: &Session) -> Vec<(Kind, &str, usize, u64)> {
        s.parts.iter().map(|p| (p.kind, p.name.as_str(), p.count, p.memory)).collect()
    }

    #[test]
    fn processes_belong_to_the_nearest_session_once() {
        let procs = [
            proc(1, 0, &["bash"], 100),
            proc(2, 1, &["claude"], 10),
            proc(3, 2, &["claude"], 1),
            proc(4, 2, &["python", "/opt/memora-server"], 2),
            proc(5, 2, &["npm", "exec", "@playwright/mcp@latest"], 3),
            proc(6, 5, &["sh", "-c", "playwright-mcp"], 1),
            proc(7, 6, &["node", "/x/node_modules/.bin/playwright-mcp"], 4),
            proc(8, 7, &["/opt/chrome"], 50),
            proc(9, 2, &["bash", "-c", "grep mcp file"], 1),
            proc(10, 9, &["grep", "mcp", "file"], 1),
            proc(11, 9, &["node", "/x/node_modules/vitest/vitest.mjs"], 7),
            proc(20, 1, &["claude"], 30),
        ];
        let files = r#"{"pid":2,"sessionId":"a","cwd":"/home/me/app","startedAt":5,"procStart":"2","status":"busy","name":"private"}
            {"pid":20,"sessionId":"old","cwd":"/gone","startedAt":1,"procStart":"999"}"#;
        let all = group(Some("Ubuntu"), files, &procs, |_| Some(1.0));
        // Файл від іншого процесу з тим самим номером не підходить, а без файлу `claude` може бути звичайною програмою Claude.
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].pids(), [2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
        assert_eq!((all[0].path.as_str(), all[0].status.as_deref(), all[0].memory, all[0].cpu), ("/home/me/app", Some("busy"), 80, Some(10.0)));
        assert_eq!(
            names(&all[0]),
            [
                (Kind::Agent, "claude", 2, 11),
                (Kind::Mcp, "@playwright/mcp", 1, 8),
                (Kind::Mcp, "memora-server", 1, 2),
                (Kind::Browser, "chrome", 1, 50),
                (Kind::Test, "vitest", 1, 7),
                (Kind::Other, "bash", 1, 1),
                (Kind::Other, "grep", 1, 1)
            ]
        );
    }

    #[test]
    fn server_names_do_not_carry_secrets() {
        assert_eq!(mcp_word(&proc(1, 0, &["C:\\bin\\obscura.exe", "mcp"], 0), true).as_deref(), Some("obscura"));
        assert_eq!(mcp_word(&proc(1, 0, &["npx", "-y", "@scope/mcp-db@1.2", "postgres://user:pass@mcp"], 0), true).as_deref(), Some("@scope/mcp-db"));
        assert_eq!(mcp_word(&proc(1, 0, &["node", "TOKEN=mcp-secret"], 0), true), None);
        assert_eq!(server_name(&proc(1, 0, &["node", "--key", "https://x/?t=1", "/srv/tool/index.js"], 0)), "index");
    }
}
