import { useEffect, useRef, useState } from 'react'

const OPEN_DELAY = 140
const CLOSE_DELAY = 220

/** Яка картка відкрита: `later` для наведення, `now` для кліку. Порожній рядок закриває. */
export function useCards() {
  const [open, setOpen] = useState('')
  const timer = useRef(0)
  useEffect(() => () => clearTimeout(timer.current), [])
  return {
    open,
    later: (id: string) => {
      clearTimeout(timer.current)
      // Між сусідніми іконками картки перемикаються одразу.
      timer.current = window.setTimeout(() => setOpen(id), id ? (open ? 0 : OPEN_DELAY) : CLOSE_DELAY)
    },
    now: (id: string) => {
      clearTimeout(timer.current)
      setOpen(id)
    },
  }
}
