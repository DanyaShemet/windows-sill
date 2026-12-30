import { expect, test } from 'vitest'
import { NOTHING, select } from './select'

const all = ['a', 'b', 'c', 'd']
const plain = { ctrl: false, shift: false }

test('icons are selected like in Explorer', () => {
  const one = select(all, NOTHING, 'c', plain)
  expect(one.ids).toEqual(['c'])
  expect(select(all, one, 'a', plain).ids).toEqual(['a'])
  expect(select(all, one, 'a', { ctrl: true, shift: false }).ids).toEqual(['c', 'a'])
  expect(select(all, one, 'c', { ctrl: true, shift: false }).ids).toEqual([])
  expect(select(all, NOTHING, 'b', { ctrl: false, shift: true }).ids).toEqual(['b'])
})

test('shift keeps the start of the range', () => {
  const shift = { ctrl: false, shift: true }
  const range = select(all, select(all, NOTHING, 'c', plain), 'a', shift)
  expect(range.ids).toEqual(['a', 'b', 'c'])
  expect(select(all, range, 'd', shift).ids).toEqual(['c', 'd'])
})
