//! Скло через Windows.UI.Composition: системний фон під вікном, обрізаний довільним радіусом.

use windows::{
    System::DispatcherQueueController,
    UI::Composition::{Compositor, Desktop::DesktopWindowTarget},
    Win32::{
        Foundation::{HWND, TRUE},
        Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute},
        System::WinRT::{Composition::ICompositorDesktopInterop, *},
    },
    core::{Interface, Result},
};
use windows::Foundation::Numerics::Vector2;

/// Поки ці об'єкти живі, скло лишається у вікні.
pub struct Glass {
    _target: DesktopWindowTarget,
    _compositor: Compositor,
}

pub fn dispatcher() -> Result<DispatcherQueueController> {
    unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        })
    }
}

pub fn apply(hwnd: HWND, radius: f32) -> Result<Glass> {
    let compositor = Compositor::new()?;
    let on = TRUE;
    unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &raw const on as *const _, 4)?;
        let interop: ICompositorDesktopInterop = compositor.cast()?;
        // false: дерево Composition лежить під дочірніми вікнами, тобто під WebView2.
        let target = interop.CreateDesktopWindowTarget(hwnd, false)?;
        let visual = compositor.CreateSpriteVisual()?;
        visual.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        visual.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
        let clip = compositor.CreateRectangleClip()?;
        let mut r = windows::Win32::Foundation::RECT::default();
        windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut r)?;
        clip.SetRight(r.right as f32)?;
        clip.SetBottom(r.bottom as f32)?;
        let corner = Vector2 { x: radius, y: radius };
        clip.SetTopLeftRadius(corner)?;
        clip.SetTopRightRadius(corner)?;
        clip.SetBottomLeftRadius(corner)?;
        clip.SetBottomRightRadius(corner)?;
        visual.SetClip(&clip)?;
        target.SetRoot(&visual)?;
        Ok(Glass { _target: target, _compositor: compositor })
    }
}
