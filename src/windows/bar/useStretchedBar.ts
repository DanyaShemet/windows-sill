import { useEffect } from 'react'
import { ipc } from '../../ipc'

let open = 0

/** Дає смузі місце для картки. Рахуємо відкриті: одна може з'явитися раніше, ніж зникне інша. */
export function useStretchedBar() {
  useEffect(() => {
    open += 1
    if (open === 1) void ipc.stretchBar(true)
    return () => {
      open -= 1
      if (open === 0) void ipc.stretchBar(false)
    }
  }, [])
}
