import { useEffect, useState } from 'react'

const format = new Intl.DateTimeFormat('en-US', { weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' })

/** «Mon 28 Dec, 15:54», як у дизайні. */
export function formatBarDate(date: Date): string {
  const p = Object.fromEntries(format.formatToParts(date).map((x) => [x.type, x.value]))
  return `${p.weekday} ${p.day} ${p.month}, ${p.hour}:${p.minute}`
}

export function useNow(): Date {
  const [now, setNow] = useState(() => new Date())
  useEffect(() => {
    const id = setTimeout(() => setNow(new Date()), 60_000 - (Date.now() % 60_000) + 20)
    return () => clearTimeout(id)
  }, [now])
  return now
}

/** «15:54». */
export const formatTime = (date: Date) => formatBarDate(date).slice(-5)

const long = new Intl.DateTimeFormat('en-US', { weekday: 'long', day: 'numeric', month: 'long' })

/** «Monday, 28 December». */
export function formatLongDate(date: Date): string {
  const p = Object.fromEntries(long.formatToParts(date).map((x) => [x.type, x.value]))
  return `${p.weekday}, ${p.day} ${p.month}`
}
