//! Скло через Windows.UI.Composition: системне розмиття під вікном, обрізане за формою кожної панелі.
//! Сила розмиття системна. Усе тут виконується лише в головному потоці.

use serde::Deserialize;
use std::{cell::RefCell, collections::HashMap};
use windows::{
    Foundation::Numerics::{Vector2, Vector3},
    System::DispatcherQueueController,
    UI::Composition::{CompositionBrush, Compositor, ContainerVisual, Desktop::DesktopWindowTarget},
    Win32::{
        Foundation::{HWND, TRUE},
        Graphics::{
            Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute},
            Gdi::*,
        },
        System::WinRT::{Composition::ICompositorDesktopInterop, *},
    },
    core::{Interface, Result},
};

/// Панель у CSS-пікселях відносно вікна.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Pane {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    /// Місце навколо панелі для її тіні.
    margin: f32,
    blur: bool,
    opacity: f32,
}

struct Glass {
    _target: DesktopWindowTarget,
    compositor: Compositor,
    root: ContainerVisual,
    brush: CompositionBrush,
}

thread_local! {
    static QUEUE: RefCell<Option<DispatcherQueueController>> = const { RefCell::new(None) };
    static WINDOWS: RefCell<HashMap<isize, Glass>> = RefCell::default();
}

fn create(hwnd: HWND) -> Result<Glass> {
    QUEUE.with_borrow_mut(|q| {
        if q.is_none() {
            *q = unsafe {
                CreateDispatcherQueueController(DispatcherQueueOptions {
                    dwSize: size_of::<DispatcherQueueOptions>() as u32,
                    threadType: DQTYPE_THREAD_CURRENT,
                    apartmentType: DQTAT_COM_NONE,
                })
            }
            .ok();
        }
    });
    let compositor = Compositor::new()?;
    let on = TRUE;
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &raw const on as *const _, 4)? };
    let interop: ICompositorDesktopInterop = compositor.cast()?;
    // false: дерево лежить під дочірніми вікнами, тобто під WebView2.
    let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
    let root = compositor.CreateContainerVisual()?;
    target.SetRoot(&root)?;
    let brush = compositor.CreateHostBackdropBrush()?.cast()?;
    Ok(Glass { _target: target, compositor, root, brush })
}

/// Малює скло під панелями. Порожній список прибирає його.
pub fn set(hwnd: HWND, panes: &[Pane], scale: f32) -> Result<()> {
    WINDOWS.with_borrow_mut(|all| {
        let glass = match all.entry(hwnd.0 as isize) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => e.insert(create(hwnd)?),
        };
        let children = glass.root.Children()?;
        children.RemoveAll()?;
        for p in panes.iter().filter(|p| p.blur) {
            let (width, height) = (p.width * scale, p.height * scale);
            let corner = Vector2 { x: p.radius * scale, y: p.radius * scale };
            let clip = glass.compositor.CreateRectangleClip()?;
            clip.SetRight(width)?;
            clip.SetBottom(height)?;
            clip.SetTopLeftRadius(corner)?;
            clip.SetTopRightRadius(corner)?;
            clip.SetBottomLeftRadius(corner)?;
            clip.SetBottomRightRadius(corner)?;
            let visual = glass.compositor.CreateSpriteVisual()?;
            visual.SetOffset(Vector3 { x: p.x * scale, y: p.y * scale, z: 0.0 })?;
            visual.SetSize(Vector2 { x: width, y: height })?;
            visual.SetBrush(&glass.brush)?;
            visual.SetClip(&clip)?;
            visual.SetOpacity(p.opacity)?;
            children.InsertAtTop(&visual)?;
        }
        Ok(())
    })
}

pub fn forget(hwnd: HWND) {
    WINDOWS.with_borrow_mut(|all| all.remove(&(hwnd.0 as isize)));
}

/// Поза панелями вікно не існує: кліки проходять до столу.
pub fn clip_window(hwnd: HWND, panes: &[Pane], scale: f32) {
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        for p in panes {
            let margin = p.margin;
            let part = CreateRectRgn(
                ((p.x - margin) * scale).floor() as i32,
                ((p.y - margin) * scale).floor() as i32,
                ((p.x + p.width + margin) * scale).ceil() as i32,
                ((p.y + p.height + margin) * scale).ceil() as i32,
            );
            CombineRgn(Some(region), Some(region), Some(part), RGN_OR);
            let _ = DeleteObject(part.into());
        }
        // Після успіху регіон належить системі.
        if SetWindowRgn(hwnd, Some(region), true) == 0 {
            let _ = DeleteObject(region.into());
        }
    }
}
