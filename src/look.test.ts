import { expect, test } from 'vitest'
import type { Settings } from './ipc'
import { DEFAULT_LOOK, ownWallpaper, PRESETS, sameLook, saveTheme, withLook } from './look'

const widget = { id: 1, kind: 'clock', c: 0, r: 0, w: 3, h: 1, alpha: 10, radius: 5 } as const
const settings = { ...DEFAULT_LOOK, layout: [widget] } as unknown as Settings

test('a preset matches only together with its wallpaper', () => {
  expect(sameLook(PRESETS[0]!, { ...PRESETS[0]! })).toBe(true)
  expect(sameLook(PRESETS[0]!, { ...PRESETS[0]!, wallpaper: { kind: 'live', file: 'x' } })).toBe(false)
  expect(sameLook(PRESETS[0]!, { ...PRESETS[0]!, radius: 1 })).toBe(false)
})

test('own wallpaper outlives a preset', () => {
  const live = { kind: 'live', file: 'C:\\x\\project.json' } as const
  const chalk = { kind: 'picture', file: 'chalk.jpg' } as const
  expect(ownWallpaper({ running: true, current: live, original: 'C:\\old.jpg' }, null)).toEqual(live)
  expect(ownWallpaper({ running: true, current: chalk, original: 'C:\\old.jpg' }, live)).toEqual(live)
  expect(ownWallpaper({ running: true, current: chalk, original: 'C:\\old.jpg' }, null)).toEqual({ kind: 'picture', file: 'C:\\old.jpg' })
  expect(ownWallpaper({ running: false, current: chalk, original: 'C:\\old.jpg' }, live)).toEqual({ kind: 'picture', file: 'C:\\old.jpg' })
  expect(ownWallpaper({ running: true, current: chalk, original: null }, null)).toBeNull()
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
