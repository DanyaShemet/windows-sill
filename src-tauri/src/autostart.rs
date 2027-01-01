//! Запуск разом із Windows: завдання Планувальника. Програми з розділу `Run` Windows навмисно затримує на десятки секунд.
//! Якщо завдання створити не можна, лишається `Run`.

use crate::{
    guard::AUTOSTART,
    util::{log, set_registry_text},
};
use std::{env, thread};
use windows::{
    Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        System::{Com::*, Registry::*, TaskScheduler::*, Variant::VARIANT},
    },
    core::*,
};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Тут диспетчер завдань позначає вимкнені програми, не чіпаючи самого запису.
const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const NAME: PCWSTR = w!("Sill");

fn command() -> std::io::Result<String> {
    Ok(format!("\"{}\" {AUTOSTART}", std::env::current_exe()?.display()))
}

pub fn is_on() -> bool {
    in_run() || on_com_thread(|| has_task(&task_name())).unwrap_or(false)
}

fn in_run() -> bool {
    let mut value = [0u16; 1024];
    let mut size = size_of_val(&value) as u32;
    let mut approved = [0u8; 12];
    let mut approved_size = approved.len() as u32;
    unsafe {
        let found = RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, Some(value.as_mut_ptr() as *mut _), Some(&mut size));
        let _ = RegGetValueW(HKEY_CURRENT_USER, APPROVED, NAME, RRF_RT_REG_BINARY, None, Some(approved.as_mut_ptr() as *mut _), Some(&mut approved_size));
        let value = String::from_utf16_lossy(&value[..(size as usize / 2).saturating_sub(1).min(value.len())]);
        // Непарне число означає «вимкнено». Запис зі старою адресою програми теж не рахується.
        found.is_ok() && approved[0] & 1 == 0 && command().is_ok_and(|c| c == value)
    }
}

pub fn set(on: bool) -> std::result::Result<(), String> {
    let command = command().map_err(|e| e.to_string())?;
    let in_task = if on {
        on_com_thread(|| create_task(&task_name())).inspect_err(|e| log(format!("logon task was not created: {e}"))).is_ok()
    } else {
        on_com_thread(|| delete_task(&task_name())).map_err(|e| e.to_string())?;
        false
    };
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME);
    }
    set_registry_text(RUN, NAME, (on && !in_task).then_some(command.as_str())).map_err(|e| e.to_string())
}

/// Версії до 0.2.7 записували себе в `Run`. Вимкнений там запуск лишається вимкненим.
pub fn migrate() {
    if in_run() && let Err(e) = set(true) {
        log(format!("autostart was not moved to a task: {e}"));
    }
}

// ---------- завдання ----------

/// Завдання всіх користувачів лежать в одній теці.
fn task_name() -> String {
    format!("Sill ({})", env::var("USERNAME").unwrap_or_default())
}

/// Власний потік: у того, хто питає, COM може бути не запущений або запущений інакше.
fn on_com_thread<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    let work = move || unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let result = f();
        CoUninitialize();
        result
    };
    thread::spawn(work).join().unwrap_or_else(|_| Err(Error::empty()))
}

fn folder() -> Result<ITaskFolder> {
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let none = VARIANT::default();
        service.Connect(&none, &none, &none, &none)?;
        service.GetFolder(&BSTR::from("\\"))
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Завдання вмикається при вході лише цього користувача: для решти потрібні права адміністратора.
/// Типові межі завдань (зупинка від батареї, три доби роботи, низький пріоритет) знято.
fn task_xml(user: &str, exe: &str) -> String {
    let (user, exe) = (escape(user), escape(exe));
    format!(
        r#"<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<RegistrationInfo><Description>Opens Sill when you sign in</Description></RegistrationInfo>
<Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
<Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
<Settings>
<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
<IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd></IdleSettings>
<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
<Priority>4</Priority>
</Settings>
<Actions Context="Author"><Exec><Command>"{exe}"</Command><Arguments>{AUTOSTART}</Arguments></Exec></Actions>
</Task>"#
    )
}

fn create_task(name: &str) -> Result<()> {
    let user = format!("{}\\{}", env::var("USERDOMAIN").unwrap_or_default(), env::var("USERNAME").unwrap_or_default());
    let exe = env::current_exe().map_err(|_| Error::empty())?;
    let xml = task_xml(&user, &exe.to_string_lossy());
    let none = VARIANT::default();
    unsafe { folder()?.RegisterTask(&BSTR::from(name), &BSTR::from(xml), TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &none)? };
    Ok(())
}

fn delete_task(name: &str) -> Result<()> {
    match unsafe { folder()?.DeleteTask(&BSTR::from(name), 0) } {
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(()),
        other => other,
    }
}

/// Вимкнене в Планувальнику завдання або завдання зі старою адресою програми не рахується.
fn has_task(name: &str) -> Result<bool> {
    let exe = env::current_exe().map_err(|_| Error::empty())?;
    unsafe {
        let task = folder()?.GetTask(&BSTR::from(name))?;
        Ok(task.Enabled()?.as_bool() && String::from_utf16_lossy(&task.Xml()?).contains(&escape(&exe.to_string_lossy())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_is_created_and_deleted_without_admin_rights() {
        let name = format!("Sill test {}", std::process::id());
        let result = on_com_thread(move || {
            create_task(&name)?;
            let created = has_task(&name);
            delete_task(&name)?;
            // Повторне видалення не є помилкою.
            delete_task(&name)?;
            Ok((created?, has_task(&name).is_err()))
        });
        assert_eq!(result.unwrap(), (true, true));
    }

    #[test]
    fn names_are_escaped() {
        assert!(task_xml("PC\\A&B", "C:\\a.exe").contains("<UserId>PC\\A&amp;B</UserId>"));
    }
}
