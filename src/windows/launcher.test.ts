import { expect, test } from 'vitest'
import type { App, Entry } from '../ipc'
import { byLetter, dropIndex, formatUsed, isOpen, moveItem, moveToGroup, searchApps } from './launcher'

const entry = (name: string, target = ''): Entry => ({ id: name, name, icon: null, target })
const app = (id: string): App => ({ id, name: id, icon: null, windows: [], active: null, recent: 0 })

test('search puts the best matches first', () => {
  const apps = [entry('Recorder'), entry('Visual Studio Code'), entry('Codecs'), entry('Paint')]
  expect(searchApps(apps, ' cod ').map((a) => a.name)).toEqual(['Codecs', 'Visual Studio Code'])
  expect(searchApps(apps, 'cord').map((a) => a.name)).toEqual(['Recorder'])
  expect(searchApps([{ ...entry('Калькулятор'), id: 'Microsoft.WindowsCalculator' }], 'cal')).toHaveLength(1)
})

test('open window is matched by id or by program path', () => {
  expect(isOpen(entry('Chrome'), app('Chrome'))).toBe(true)
  expect(isOpen(entry('Tool', 'C:\\Tool.exe'), app('c:\\tool.EXE'))).toBe(true)
  expect(isOpen(entry('Tool'), app(''))).toBe(false)
  expect(isOpen(entry('Docker', 'C:\\Docker\\Docker.exe'), app('C:\\Docker\\frontend\\Docker.exe'))).toBe(true)
  expect(isOpen(entry('Docker', 'C:\\Docker\\Docker.exe'), app('C:\\Docker\\frontend\\Other Docker.exe'))).toBe(false)
  expect(isOpen(entry('Docker', 'C:\\Docker\\Docker.exe'), app('C:\\Other\\Docker.exe'))).toBe(false)
})

test('app is in one group at most and empty groups go away', () => {
  const groups = [{ name: 'A', apps: ['x'] }, { name: 'B', apps: ['y'] }]
  expect(moveToGroup(groups, 'x', 1)).toEqual([{ name: 'B', apps: ['y', 'x'] }])
  expect(moveToGroup(groups, 'x', -1)).toEqual([{ name: 'B', apps: ['y'] }])
})

test('moves an item both ways', () => {
  expect(moveItem(['a', 'b', 'c'], 0, 2)).toEqual(['b', 'c', 'a'])
  expect(moveItem(['a', 'b', 'c'], 2, 0)).toEqual(['c', 'a', 'b'])
})

test('dragging past the line pins or unpins an app', () => {
  // Чотири закріплені, перетягуємо першу й другу з відкритих.
  expect(dropIndex(4, -20, 4, true)).toBeNull()
  expect(dropIndex(4, -30, 4, true)).toBe(4)
  expect(dropIndex(4, -70, 4, true)).toBe(3)
  expect(dropIndex(5, -30, 4, true)).toBeNull()
  expect(dropIndex(5, -999, 4, true)).toBe(0)
  expect(dropIndex(4, 200, 4, true)).toBeNull()
  expect(dropIndex(1, 999, 4, false)).toBe(3)
  // Відкрита програма за рискою відкріплюється, закрита лишається останньою.
  expect(dropIndex(1, 999, 4, true)).toBe(4)
  expect(dropIndex(3, 25, 4, true)).toBe(3)
  expect(dropIndex(3, 35, 4, true)).toBe(4)
  expect(dropIndex(1, -40, 4, true)).toBe(0)
})

test('time of use reads naturally', () => {
  const now = new Date(2026, 11, 28, 15, 54)
  const at = (...d: [number, number, number, number, number]) => formatUsed(new Date(...d).getTime() / 1000, now)
  expect(at(2026, 11, 28, 15, 42)).toBe('12 minutes ago')
  expect(at(2026, 11, 28, 12, 50)).toBe('3 hours ago')
  expect(at(2026, 11, 27, 23, 59)).toBe('Yesterday')
  expect(at(2026, 11, 26, 9, 0)).toBe('Saturday')
  expect(at(2026, 10, 3, 9, 0)).toBe('3 Nov')
})

test('apps are listed by letter, the rest goes first', () => {
  const app = (name: string) => ({ id: name, name, icon: null, target: '' })
  const list = byLetter(['zoom', '7-Zip', 'Ярлик', 'Zebra', 'Їжак'].map(app))
  expect(list.map((g) => [g.letter, g.apps.map((a) => a.name)])).toEqual([
    ['#', ['7-Zip']],
    ['Z', ['Zebra', 'zoom']],
    ['Ї', ['Їжак']],
    ['Я', ['Ярлик']],
  ])
})
