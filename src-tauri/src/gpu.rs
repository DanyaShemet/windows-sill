//! Відеокарта за лічильниками, з яких бере дані й диспетчер завдань.

use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};
use windows::{
    Win32::{Graphics::Dxgi::*, System::Performance::*},
    core::*,
};

/// Менше за це має лише вбудована відеокарта: працює вона в пам'яті комп'ютера.
const OWN_MEMORY: usize = 1 << 30;

/// Байти.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Memory {
    used: u64,
    /// Обсяг пам'яті самої відеокарти. `None`: вбудована, бере частину RAM, і межа Windows для неї не є окремою пам'яттю.
    total: Option<u64>,
}

/// Відкритий запит: лічильникам навантаження потрібне попереднє вимірювання.
struct Counter(Mutex<Option<(isize, isize)>>);

impl Counter {
    const fn new() -> Self {
        Self(Mutex::new(None))
    }

    /// Назва екземпляра й значення.
    fn read(&self, path: PCWSTR) -> Option<Vec<(String, f64)>> {
        let mut open = self.0.lock().unwrap();
        unsafe {
            let (query, counter) = match *open {
                Some((q, c)) => (PDH_HQUERY(q as *mut _), PDH_HCOUNTER(c as *mut _)),
                None => {
                    let (mut q, mut c) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
                    if PdhOpenQueryW(None, 0, &mut q) != 0 {
                        return None;
                    }
                    if PdhAddEnglishCounterW(q, path, 0, &mut c) != 0 {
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
            Some(std::slice::from_raw_parts(items, count as usize).iter().map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue)).collect())
        }
    }
}

/// Найзавантаженіший вузол, відсоток. Перший виклик лише починає відлік.
pub fn load() -> Option<f64> {
    static ENGINES: Counter = Counter::new();
    let mut engines: HashMap<String, f64> = HashMap::new();
    for (name, value) in ENGINES.read(w!("\\GPU Engine(*)\\Utilization Percentage"))? {
        // pid_12_luid_…_eng_0_engtype_3D: один вузол ділять кілька програм.
        if let Some(at) = name.find("luid") {
            *engines.entry(name[at..].into()).or_default() += value;
        }
    }
    engines.into_values().reduce(f64::max).map(|v| v.min(100.0))
}

/// Основна відеокарта: назва в лічильниках і обсяг власної пам'яті.
fn adapter() -> Option<&'static (String, Option<u64>)> {
    static ADAPTER: OnceLock<Option<(String, Option<u64>)>> = OnceLock::new();
    ADAPTER
        .get_or_init(|| unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            let all = (0..).map_while(|i| factory.EnumAdapters1(i).ok()).filter_map(|a| a.GetDesc1().ok());
            let main = all.filter(|a| a.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0).max_by_key(|a| a.DedicatedVideoMemory)?;
            let name = format!("luid_0x{:08x}_0x{:08x}", main.AdapterLuid.HighPart, main.AdapterLuid.LowPart);
            Some((name, (main.DedicatedVideoMemory >= OWN_MEMORY).then_some(main.DedicatedVideoMemory as u64)))
        })
        .as_ref()
}

pub fn memory() -> Option<Memory> {
    static OWN: Counter = Counter::new();
    static SHARED: Counter = Counter::new();
    let (name, total) = adapter()?;
    let list = if total.is_some() { OWN.read(w!("\\GPU Adapter Memory(*)\\Dedicated Usage")) } else { SHARED.read(w!("\\GPU Adapter Memory(*)\\Shared Usage")) }?;
    let mine: Vec<f64> = list.iter().filter(|(n, _)| n.to_lowercase().starts_with(name)).map(|(_, v)| *v).collect();
    (!mine.is_empty()).then(|| Memory { used: mine.iter().sum::<f64>() as u64, total: *total })
}

/// Відеопам'ять за номером процесу. `Shared Usage` на вбудованій відеокарті лише росте й доходить до сотень гігабайтів,
/// а `Local Usage` сходиться із загальною цифрою.
pub fn by_process() -> HashMap<u32, u64> {
    static PROCESSES: Counter = Counter::new();
    let mut out = HashMap::new();
    for (name, value) in PROCESSES.read(w!("\\GPU Process Memory(*)\\Local Usage")).unwrap_or_default() {
        if let Some(pid) = name.strip_prefix("pid_").and_then(|n| n.split('_').next()?.parse().ok()) {
            *out.entry(pid).or_default() += value as u64;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_agree() {
        // На машині без відеокарти лічильників немає.
        let Some(m) = memory() else { return };
        assert!(m.total.is_none_or(|t| m.used <= t));
        // Хибний лічильник давав би сотні гігабайтів.
        assert!(by_process().values().all(|v| *v < 100 << 30));
    }
}
