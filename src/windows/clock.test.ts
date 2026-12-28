import { expect, test } from 'vitest'
import { formatBarDate } from './clock'

test('matches the design format', () => {
  expect(formatBarDate(new Date(2026, 11, 28, 15, 54))).toBe('Mon 28 Dec, 15:54')
})

test('midnight is 00, not 24', () => {
  expect(formatBarDate(new Date(2026, 8, 3, 0, 5))).toBe('Thu 3 Sep, 00:05')
})
