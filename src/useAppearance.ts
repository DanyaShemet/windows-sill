import { useLayoutEffect } from 'react'
import type { Settings } from './ipc'

export function useAppearance(settings: Settings | null) {
  const appearance = settings?.appearance ?? 'system'
  const blur = settings?.blur ?? true
  useLayoutEffect(() => {
    const dark = matchMedia('(prefers-color-scheme: dark)')
    const apply = () => {
      document.documentElement.dataset.theme = appearance === 'system' ? (dark.matches ? 'dark' : 'light') : appearance
    }
    document.documentElement.dataset.blur = blur ? 'on' : 'off'
    apply()
    dark.addEventListener('change', apply)
    return () => dark.removeEventListener('change', apply)
  }, [appearance, blur])
}
