import type { App, Entry, Group } from '../ipc'

/** Найбільше закріплених програм. */
export const MAX_DOCK = 10
/** Стільки програм разом із відкритими вміщається в док (`DOCK_ZONE` у bars.rs). */
export const MAX_SLOTS = 14
/** Ширина місця однієї програми в доку, як у Dock.css. */
export const SLOT = 42
/** Від середини риски між закріпленими й рештою до найближчої програми зліва та справа. */
const LINE = { left: 8.5, right: 5.5 }

/**
 * Куди стане перетягнута програма. Закріплені міняються місцями, а за рискою (`pins`) відкріплюються, якщо відкриті.
 * Решта закріплюється, щойно її середина перетне риску, інакше `null`: повернеться на місце.
 */
export function dropIndex(from: number, by: number, pins: number, running: boolean): number | null {
  const outside = by - ((pins - 1 - from) * SLOT + SLOT / 2 + LINE.left)
  if (from < pins && running && outside > 0) return pins
  if (from < pins) return Math.max(0, Math.min(pins - 1, from + Math.round(by / SLOT)))
  const past = -(by + (from - pins) * SLOT + SLOT / 2 + LINE.right)
  return pins > 0 && past > 0 ? Math.max(0, pins - Math.round(past / SLOT)) : null
}

/**
 * Вікно без власного AppUserModelID упізнаємо за шляхом до програми. Ярлик Docker запускає файл,
 * який відкриває однойменний із вкладеної теки, тому однакова назва всередині теки програми теж підходить.
 */
export function isOpen(entry: Entry, app: App): boolean {
  if (app.id === entry.id) return true
  const [target, path] = [entry.target.toLowerCase(), app.id.toLowerCase()]
  const name = target.lastIndexOf('\\') + 1
  return name > 0 && path.startsWith(target.slice(0, name)) && path.endsWith(target.slice(name - 1))
}

export const pick = (apps: Entry[], ids: string[]) => ids.flatMap((id) => apps.find((a) => a.id === id) ?? [])

export function moveItem<T>(list: T[], from: number, to: number): T[] {
  const next = [...list]
  next.splice(to, 0, ...next.splice(from, 1))
  return next
}

/**
 * Спершу назви, що починаються із запиту, далі слова, далі решта збігів.
 * Останнім іде збіг у системному імені: «cal» знаходить «Калькулятор» (Microsoft.WindowsCalculator).
 */
export function searchApps(apps: Entry[], query: string): Entry[] {
  const q = query.trim().toLowerCase()
  const rank = (name: string, id: string) => (name.startsWith(q) ? 0 : name.includes(` ${q}`) ? 1 : name.includes(q) ? 2 : id.includes(q) ? 3 : 4)
  return apps
    .map((app) => ({ app, rank: rank(app.name.toLowerCase(), app.id.toLowerCase()) }))
    .filter((r) => r.rank < 4)
    .sort((a, b) => a.rank - b.rank)
    .map((r) => r.app)
}

const names = new Intl.Collator(['en', 'uk'], { sensitivity: 'base', numeric: true })

/** Програми за першою літерою. Усе, що починається не з літери, йде першим під «#». */
export function byLetter(apps: Entry[]): { letter: string; apps: Entry[] }[] {
  const letterOf = (name: string) => (/^\p{L}/u.test(name) ? name.charAt(0).toUpperCase() : '#')
  const groups = Map.groupBy([...apps].sort((a, b) => names.compare(a.name, b.name)), (a) => letterOf(a.name))
  return [...groups].map(([letter, list]) => ({ letter, apps: list })).sort((a, b) => Number(b.letter === '#') - Number(a.letter === '#') || names.compare(a.letter, b.letter))
}

/** Програма живе щонайбільше в одній групі, порожні групи зникають. `to` поза списком прибирає її звідусіль. */
export function moveToGroup(groups: Group[], id: string, to: number): Group[] {
  return groups
    .map((g, i) => ({ ...g, apps: i === to ? [...g.apps.filter((a) => a !== id), id] : g.apps.filter((a) => a !== id) }))
    .filter((g) => g.apps.length > 0)
}

const relative = new Intl.RelativeTimeFormat('en-US', { numeric: 'auto' })
const capital = (s: string) => s.charAt(0).toUpperCase() + s.slice(1)

/** «12 minutes ago», «Yesterday», «Saturday», «3 Nov». `used` у секундах. */
export function formatUsed(used: number, now: Date): string {
  const then = new Date(used * 1000)
  const minutes = Math.max(0, Math.floor((now.getTime() - then.getTime()) / 60_000))
  const midnight = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()
  // Округлення прибирає годину переходу на літній час.
  const days = Math.round((midnight(now) - midnight(then)) / 86_400_000)
  if (days < 1) return minutes < 1 ? 'Just now' : minutes < 60 ? relative.format(-minutes, 'minute') : relative.format(-Math.floor(minutes / 60), 'hour')
  if (days === 1) return capital(relative.format(-1, 'day'))
  if (days < 7) return then.toLocaleDateString('en-US', { weekday: 'long' })
  return then.toLocaleDateString('en-GB', { day: 'numeric', month: 'short' })
}
