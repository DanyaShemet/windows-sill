import { expect, test } from 'vitest'
import type { Settings } from './ipc'
import { DEFAULT_LOOK, PRESETS, sameLook, saveTheme, withLook } from './look'

const widget = { id: 1, kind: 'clock', c: 0, r: 0, w: 3, h: 1, alpha: 10, radius: 5 } as const
const settings = { ...DEFAULT_LOOK, layout: [widget] } as unknown as Settings

test('theme without a wallpaper matches any', () => {
  const now = { ...DEFAULT_LOOK, wallpaper: { kind: 'live', file: 'x' } as const }
  expect(sameLook(DEFAULT_LOOK, now)).toBe(true)
  expect(sameLook(PRESETS[0]!, now)).toBe(false)
  expect(sameLook(PRESETS[0]!, PRESETS[0]!)).toBe(true)
})

test('only the changed value reaches widgets', () => {
  expect(withLook(settings, { radius: 20 }).layout).toEqual([{ ...widget, radius: 20 }])
  expect(withLook(settings, { accent: '#fff' }).layout).toBe(settings.layout)
})

test('saving under the same name updates the theme', () => {
  const one = saveTheme([], 'Mine', DEFAULT_LOOK)
  const two = saveTheme(one, 'Mine', { ...DEFAULT_LOOK, radius: 3 })
  expect(two).toHaveLength(1)
  expect(two[0]!.radius).toBe(3)
  expect(saveTheme(two, 'Other', DEFAULT_LOOK)).toHaveLength(2)
})
