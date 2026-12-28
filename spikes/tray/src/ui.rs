//! Видима стрічка іконок: приймає справжні кліки мишею, як це робитиме смуга.

use windows::{
    Win32::{Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*},
    core::*,
};

const CLASS: PCWSTR = w!("SillSpikeTrayStrip");
const CELL: i32 = 64;
const PAD: i32 = 12;

pub fn create() -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, w!("Sill tray strip"), WS_POPUP, 400, 120, CELL, CELL, None, None, Some(instance.into()), None)?;
        SetTimer(Some(h), 1, 500, None);
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
    }
    Ok(())
}

pub fn center(index: usize) -> Result<POINT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(FindWindowW(CLASS, None)?, &mut r)? };
    Ok(POINT { x: r.left + CELL * index as i32 + CELL / 2, y: r.top + CELL / 2 })
}

extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_TIMER => {
                let width = CELL * crate::visible().len().max(1) as i32;
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, width, CELL, SWP_NOMOVE | SWP_NOACTIVATE);
                let _ = InvalidateRect(Some(h), None, false);
                LRESULT(0)
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                let index = (lp.0 as i16 as i32 / CELL) as usize;
                if let Some(item) = crate::visible().get(index) {
                    crate::press(item, msg == WM_RBUTTONUP);
                }
                LRESULT(0)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                let mut all = RECT::default();
                let _ = GetClientRect(h, &mut all);
                FillRect(dc, &all, HBRUSH(GetStockObject(DKGRAY_BRUSH).0));
                for (n, item) in crate::visible().iter().enumerate() {
                    let _ = DrawIconEx(dc, n as i32 * CELL + PAD, PAD, HICON(item.copy as *mut _), CELL - 2 * PAD, CELL - 2 * PAD, 0, None, DI_NORMAL);
                }
                let _ = EndPaint(h, &ps);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, msg, wp, lp),
        }
    }
}
