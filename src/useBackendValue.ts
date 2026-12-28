import { useEffect, useState } from 'react'
import { currentWindow } from './ipc'

/** Початкове значення з команди, далі оновлення з події. */
export function useBackendValue<T>(load: () => Promise<T>, event: string): T | null {
  const [value, setValue] = useState<T | null>(null)
  useEffect(() => {
    let live = true
    let updated = false
    const stop = currentWindow.listen<T>(event, (e) => {
      updated = true
      setValue(e.payload)
    })
    // Спершу підписка, потім запит: інакше зміна між ними загубилася б.
    void stop.then(load).then((v) => {
      if (live && !updated) setValue(v)
    })
    return () => {
      live = false
      void stop.then((f) => f())
    }
  }, [load, event])
  return value
}
