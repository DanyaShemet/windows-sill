import { useLayoutEffect } from 'react'
import type { Look } from './ipc'
import { DEFAULT_LOOK, isDark, lookStyle } from './look'

export function useAppearance(look: Look | null) {
  useLayoutEffect(() => {
    const now = look ?? DEFAULT_LOOK
    const root = document.documentElement
    const system = matchMedia('(prefers-color-scheme: dark)')
    const apply = () => {
      root.dataset.theme = isDark(now) ? 'dark' : 'light'
    }
    root.dataset.blur = now.blur ? 'on' : 'off'
    root.dataset.clock = now.clockFont
    for (const [name, value] of Object.entries(lookStyle(now))) root.style.setProperty(name, value)
    apply()
    system.addEventListener('change', apply)
    return () => system.removeEventListener('change', apply)
  }, [look])
}
