import { expect, test } from 'vitest'
import { addTime, clock, FOCUS, type Focus, monthDays, songPosition, timeLeft, toggleFocus } from './focus'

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

test('month grid starts on Monday and crosses the year', () => {
  const today = new Date(2026, 11, 29)
  const december = monthDays(today, 0)
  expect(december).toHaveLength(42)
  expect(december[0]).toEqual(new Date(2026, 10, 30))
  expect(december[1]).toEqual(new Date(2026, 11, 1))
  expect(monthDays(today, 1)[4]).toEqual(new Date(2027, 0, 1))
  expect(monthDays(new Date(2026, 0, 31), 1).filter((d) => d.getMonth() === 1)).toHaveLength(28)
})
