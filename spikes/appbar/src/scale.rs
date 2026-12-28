//! Зміна масштабу екрана лише для тестів. Microsoft не документує ці типи запитів (-3 і -4),
//! їх використовує сама програма «Параметри». У продукт це не переносимо.

use std::mem::size_of;
use windows::{
    Win32::{Devices::Display::*, Foundation::*},
    core::*,
};

const STEPS: [i32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];

#[repr(C)]
struct Get {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    min: i32,
    current: i32,
    max: i32,
}

#[repr(C)]
struct Set {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    relative: i32,
}

pub struct Screen {
    adapter: LUID,
    source: u32,
}

impl Screen {
    pub fn primary() -> Result<Self> {
        let (mut np, mut nm) = (0, 0);
        unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).ok()?;
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None).ok()?;
            let s = paths
                .iter()
                .take(np as usize)
                .map(|p| p.sourceInfo)
                .find(|s| {
                    modes.iter().take(nm as usize).any(|m| {
                        m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE
                            && m.id == s.id
                            && m.adapterId == s.adapterId
                            && m.Anonymous.sourceMode.position == POINTL::default()
                    })
                })
                .ok_or_else(|| Error::from(E_FAIL))?;
            Ok(Self { adapter: s.adapterId, source: s.id })
        }
    }

    fn header(&self, kind: i32, size: usize) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
        DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind),
            size: size as u32,
            adapterId: self.adapter,
            id: self.source,
        }
    }

    fn get(&self) -> Result<Get> {
        let mut g = Get { header: self.header(-3, size_of::<Get>()), min: 0, current: 0, max: 0 };
        WIN32_ERROR(unsafe { DisplayConfigGetDeviceInfo(&mut g.header) } as u32).ok()?;
        Ok(g)
    }

    /// Індекс рекомендованого масштабу: `min` рахується від нього.
    fn recommended(g: &Get) -> i32 {
        -g.min
    }

    pub fn current(&self) -> Result<i32> {
        let g = self.get()?;
        Ok(STEPS[(Self::recommended(&g) + g.current.clamp(g.min, g.max)) as usize])
    }

    pub fn available(&self) -> Result<Vec<i32>> {
        let g = self.get()?;
        Ok(STEPS[..=(Self::recommended(&g) + g.max) as usize].to_vec())
    }

    pub fn set(&self, percent: i32) -> Result<()> {
        let g = self.get()?;
        let index = STEPS.iter().position(|s| *s == percent).ok_or_else(|| Error::from(E_INVALIDARG))? as i32;
        let s = Set { header: self.header(-4, size_of::<Set>()), relative: index - Self::recommended(&g) };
        WIN32_ERROR(unsafe { DisplayConfigSetDeviceInfo(&s.header) } as u32).ok()
    }
}
