use windows::{
    Win32::{
        System::Com::*,
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// Друкує елементи трея, які UI Automation бачить без відкривання списку прихованих іконок.
pub fn list() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        for class in [w!("Shell_TrayWnd"), w!("TopLevelWindowForOverflowXamlIsland")] {
            let Ok(h) = FindWindowW(class, None) else {
                println!("{}: window not found", class.to_string()?);
                continue;
            };
            let root = uia.ElementFromHandle(h)?;
            let all = root.FindAll(TreeScope_Descendants, &uia.CreateTrueCondition()?)?;
            println!("{} visible={} elements={}", class.to_string()?, IsWindowVisible(h).as_bool(), all.Length()?);
            for i in 0..all.Length()? {
                let e = all.GetElement(i)?;
                let id = String::from_utf16_lossy(&e.CurrentAutomationId()?);
                if id.contains("NotifyItem") || id.contains("SystemTray") {
                    let invoke = e.GetCurrentPattern(UIA_InvokePatternId).is_ok();
                    println!("  id={id} class={} name_chars={} invoke={invoke}", String::from_utf16_lossy(&e.CurrentClassName()?), String::from_utf16_lossy(&e.CurrentName()?).chars().count());
                }
            }
        }
    }
    Ok(())
}
