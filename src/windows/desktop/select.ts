export interface Selection {
  ids: string[]
  /** Звідси рахується діапазон із Shift. */
  anchor: string | null
}

export const NOTHING: Selection = { ids: [], anchor: null }

/** Як у Провіднику: клік виділяє одну іконку, Ctrl додає або прибирає, Shift виділяє все між двома. */
export function select(all: string[], now: Selection, id: string, { ctrl, shift }: { ctrl: boolean; shift: boolean }): Selection {
  const from = now.anchor === null ? -1 : all.indexOf(now.anchor)
  if (shift && from >= 0) {
    const to = all.indexOf(id)
    const range = all.slice(Math.min(from, to), Math.max(from, to) + 1)
    return { ids: ctrl ? [...new Set([...now.ids, ...range])] : range, anchor: now.anchor }
  }
  if (!ctrl) return { ids: [id], anchor: id }
  return { ids: now.ids.includes(id) ? now.ids.filter((i) => i !== id) : [...now.ids, id], anchor: id }
}
