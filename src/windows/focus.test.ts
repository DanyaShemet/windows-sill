import { expect, test } from 'vitest'
import { addTime, clock, FOCUS, type Focus, monthCells, songPosition, timeLeft, toggleFocus } from './focus'

test('focus timer keeps the time left through a pause', () => {
  const started = toggleFocus({ state: 'idle' }, 1000)
  expect(timeLeft(started, 1000)).toBe(FOCUS)
  const paused = toggleFocus(started, 61_000)
  expect(timeLeft(paused, 999_999)).toBe(FOCUS - 60_000)
  expect(timeLeft(toggleFocus(paused, 500_000), 510_000)).toBe(FOCUS - 70_000)
  expect(timeLeft(addTime(paused, 0), 0)).toBe(FOCUS + 240_000)
  expect(timeLeft(addTime({ state: 'done' } as Focus, 0), 0)).toBe(300_000)
})

test('clock', () => {
  expect([0, 89, 1500, 3723].map(clock)).toEqual(['0:00', '1:29', '25:00', '1:02:03'])
})

test('song position moves only while playing and stops at the end', () => {
  const song = { position: 80, at: 10_000, duration: 100, playing: true }
  expect(songPosition(song, 14_000)).toBe(84)
  expect(songPosition({ ...song, playing: false }, 14_000)).toBe(80)
  expect(songPosition(song, 90_000)).toBe(100)
})

test('month starts on Monday', () => {
  const december = monthCells(new Date(2026, 11, 28))
  expect(december.indexOf(1)).toBe(1)
  expect(december.at(-1)).toBe(31)
  expect(monthCells(new Date(2026, 1, 10))).toHaveLength(6 + 28)
})
