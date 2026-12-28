/** Таймер фокусу: іде (`end`), стоїть на паузі (`left`) або завершився. */
export type Focus = { state: 'idle' } | { state: 'running'; end: number } | { state: 'paused'; left: number } | { state: 'done' }

export const MINUTE = 60_000
export const FOCUS = 25 * MINUTE

export function timeLeft(f: Focus, now: number): number {
  if (f.state === 'running') return Math.max(0, f.end - now)
  if (f.state === 'paused') return f.left
  return f.state === 'done' ? 0 : FOCUS
}

/** Головна кнопка: почати, поставити на паузу, продовжити. */
export function toggleFocus(f: Focus, now: number): Focus {
  if (f.state === 'running') return { state: 'paused', left: timeLeft(f, now) }
  return { state: 'running', end: now + (f.state === 'paused' ? f.left : FOCUS) }
}

export function addTime(f: Focus, now: number): Focus {
  if (f.state === 'paused') return { state: 'paused', left: f.left + 5 * MINUTE }
  if (f.state === 'running') return { state: 'running', end: f.end + 5 * MINUTE }
  return { state: 'running', end: now + 5 * MINUTE }
}

/** «1:29», «25:00», «1:02:03». */
export function clock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds))
  const two = (n: number) => String(n).padStart(2, '0')
  const h = Math.floor(s / 3600)
  const m = Math.floor(s / 60) % 60
  return h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`
}

/** Програма повідомляє позицію зрідка, між повідомленнями рахуємо самі. */
export function songPosition(m: { position: number; at: number; duration: number; playing: boolean }, now: number): number {
  const passed = m.playing ? Math.max(0, now - m.at) / 1000 : 0
  return Math.min(m.position + passed, m.duration)
}

/** Клітинки місяця з понеділка: спершу порожні, далі числа. */
export function monthCells(date: Date): (number | null)[] {
  const before = (new Date(date.getFullYear(), date.getMonth(), 1).getDay() + 6) % 7
  const days = new Date(date.getFullYear(), date.getMonth() + 1, 0).getDate()
  return [...Array<null>(before).fill(null), ...Array.from({ length: days }, (_, i) => i + 1)]
}
