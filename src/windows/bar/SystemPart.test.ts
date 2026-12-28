import { expect, test, vi } from 'vitest'

vi.mock('../../ipc', () => ({ ipc: {} }))
const { networkIcon, soundIcon } = await import('./SystemPart')

test('network icon follows the connection', () => {
  const wifi = (bars: number) => networkIcon({ name: 'Home', wifi: true, bars, internet: true })
  expect([networkIcon(null), wifi(0), wifi(1), wifi(2), wifi(4)]).toEqual(['offline', 'wifiWeak', 'wifiWeak', 'wifiMedium', 'wifi'])
  expect(networkIcon({ name: 'Office', wifi: false, bars: 0, internet: true })).toBe('ethernet')
})

test('muted and zero volume look the same', () => {
  expect(soundIcon({ level: 60, muted: true })).toBe('muted')
  expect(soundIcon({ level: 0, muted: false })).toBe('muted')
  expect(soundIcon({ level: 20, muted: false })).toBe('soundLow')
  expect(soundIcon({ level: 60, muted: false })).toBe('sound')
})
