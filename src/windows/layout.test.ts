import { expect, test } from 'vitest'
import { create, fit, gridOf, initial, settle } from './layout'

const grid = { cols: 16, rows: 8 }

const look = { transparency: 38, radius: 26 }

test('grid of the design and of a wide monitor', () => {
  expect(gridOf(1440, 900)).toEqual({ cols: 16, rows: 8 })
  expect(gridOf(3440, 1440)).toEqual({ cols: 38, rows: 14 })
})

test('neighbours step aside, the moved widget stays', () => {
  const list = [create(1, 'cpu', 1, 4, 0, look), create(2, 'memory', 1, 5, 0, look), create(3, 'battery', 0, 10, 0, look)]
  const next = settle(list, 1, grid)!
  expect(next[0]).toEqual(list[0])
  expect(next[2]).toEqual(list[2])
  expect([next[1]!.c, next[1]!.r]).toEqual([6, 0])
})

test('a move that leaves no room for a neighbour is refused', () => {
  expect(settle([create(1, 'cpu', 1, 0, 0, look), create(2, 'memory', 1, 1, 0, look)], 1, { cols: 3, rows: 2 })).toBeNull()
})

test('a layout from a larger screen fits a smaller one without overlaps', () => {
  const small = { cols: 9, rows: 6 }
  const list = fit(initial(grid, true, look), small)
  expect(list).toHaveLength(5)
  for (const a of list) {
    expect(a.c + a.w <= small.cols && a.r + a.h <= small.rows).toBe(true)
    for (const b of list) if (a !== b) expect(a.c < b.c + b.w && b.c < a.c + a.w && a.r < b.r + b.h && b.r < a.r + a.h).toBe(false)
  }
})
