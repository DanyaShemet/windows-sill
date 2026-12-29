import { useEffect, useState } from 'react'

/** Питає `load`, доки `on`: наступний запит лише після відповіді на попередній. */
export function usePolled<T>(load: () => Promise<T>, every: number, on: boolean): T | null {
  const [value, setValue] = useState<T | null>(null)
  useEffect(() => {
    if (!on) return
    let live = true
    let timer = 0
    const read = async () => {
      const next = await load()
      if (!live) return
      setValue(next)
      timer = window.setTimeout(read, every)
    }
    void read()
    return () => {
      live = false
      clearTimeout(timer)
      // Інший запит має інші цифри, старі під його назвою збрехали б.
      setValue(null)
    }
  }, [load, every, on])
  return value
}
