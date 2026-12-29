import type { Look, Widget, WidgetKind } from '../ipc'

export const CELL = 72
export const STEP = 88
export const LEFT = 16
/** Нижче плаваючої смуги й вище дока. */
export const TOP = 74
const BOTTOM = 80

export interface Grid {
  cols: number
  rows: number
}

/** Розміри від малого до великого, у клітинках. */
export const SIZES: Record<WidgetKind, [number, number][]> = {
  clock: [[3, 1], [4, 2], [6, 3]],
  music: [[3, 1], [4, 2], [4, 5]],
  cpu: [[2, 1], [2, 2], [4, 2]],
  memory: [[2, 1], [2, 2], [4, 2]],
  battery: [[4, 1], [5, 1], [6, 1]],
  developer: [[3, 2], [4, 2], [5, 2]],
}

export const KINDS = Object.keys(SIZES) as WidgetKind[]

export function gridOf(width: number, height: number): Grid {
  const fit = (space: number) => Math.max(1, Math.floor((space + STEP - CELL) / STEP))
  return { cols: fit(width - LEFT * 2), rows: fit(height - TOP - BOTTOM) }
}

export const rectOf = (w: Pick<Widget, 'c' | 'r' | 'w' | 'h'>) => ({
  x: LEFT + w.c * STEP,
  y: TOP + w.r * STEP,
  width: w.w * STEP - (STEP - CELL),
  height: w.h * STEP - (STEP - CELL),
})

const hit = (a: Widget, b: Widget) => a.c < b.c + b.w && b.c < a.c + a.w && a.r < b.r + b.h && b.r < a.r + a.h

const clamp = (v: number, max: number) => Math.max(0, Math.min(max, v))

export const inside = (w: Widget, g: Grid): Widget => ({ ...w, c: clamp(w.c, g.cols - w.w), r: clamp(w.r, g.rows - w.h) })

/** Найближче вільне місце. */
export function near(w: Widget, placed: Widget[], g: Grid): Widget | null {
  let best: Widget | null = null
  let shortest = Infinity
  for (let r = 0; r + w.h <= g.rows; r++) {
    for (let c = 0; c + w.w <= g.cols; c++) {
      const at = { ...w, c, r }
      const distance = Math.abs(c - w.c) + Math.abs(r - w.r) * 1.2
      if (distance < shortest && !placed.some((p) => hit(p, at))) {
        best = at
        shortest = distance
      }
    }
  }
  return best
}

/** Віджет `id` лишається на місці, а ті, кого він накрив, відсуваються. `null`, якщо комусь не вистачило місця. */
export function settle(list: Widget[], id: number, g: Grid): Widget[] | null {
  const lead = list.find((w) => w.id === id)!
  const placed = [lead, ...list.filter((w) => w.id !== id && !hit(w, lead))]
  for (const w of list.filter((w) => w.id !== id && hit(w, lead))) {
    const at = near(w, placed, g)
    if (!at) return null
    placed.push(at)
  }
  return list.map((w) => placed.find((p) => p.id === w.id)!)
}

/** Збережену розкладку на меншому екрані зсуваємо, а чому не вистачило місця, не показуємо. */
export function fit(list: Widget[], g: Grid): Widget[] {
  const placed: Widget[] = []
  for (const w of list) {
    const at = near(inside(w, g), placed, g)
    if (at) placed.push(at)
  }
  return placed
}

export const create = (id: number, kind: WidgetKind, size: number, c: number, r: number, look: Pick<Look, 'transparency' | 'radius'>): Widget => {
  const [w, h] = SIZES[kind][size]!
  return { id, kind, c, r, w, h, alpha: look.transparency, radius: look.radius }
}

export function initial(g: Grid, battery: boolean, look: Pick<Look, 'transparency' | 'radius'>): Widget[] {
  const c = g.cols - 4
  const list = [create(1, 'clock', 2, 0, 0, look), create(2, 'music', 1, c, 0, look), create(3, 'cpu', 1, c, 2, look), create(4, 'memory', 1, c + 2, 2, look)]
  if (battery) list.push(create(5, 'battery', 0, c, 4, look))
  return fit(list, g)
}
