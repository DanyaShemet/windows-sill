import { expect, test } from 'vitest'
import type { Session, SystemDetail } from '../../ipc'
import { pressure, servers, titleOf } from './agents'

const GB = 1024 ** 3
const session = (path: string, mcp: [string, number, number][] = []): Session => ({
  id: path,
  place: null,
  path,
  started: null,
  status: null,
  cpu: null,
  memory: 0,
  parts: mcp.map(([name, count, memory]) => ({ kind: 'mcp', name, count, cpu: null, memory })),
})

test('the same server is counted across sessions', () => {
  expect(servers([session('a', [['db', 1, 5], ['web', 1, 9]]), session('b', [['db', 2, 6]])])).toEqual([
    { name: 'db', copies: 3, sessions: 2, memory: 11 },
    { name: 'web', copies: 1, sessions: 1, memory: 9 },
  ])
})

test('a session is named after its Orca worktree', () => {
  const trees = [
    { path: 'D:/work/app', repo: 'app', name: 'app' },
    { path: '\\\\wsl.localhost\\Ubuntu\\home\\me\\trees\\fix', repo: 'shop', name: 'Fix cart' },
  ]
  expect(titleOf(session('D:\\work\\app'), trees)).toEqual({ title: 'app', tree: '' })
  expect(titleOf(session('/home/me/trees/fix/src'), trees)).toEqual({ title: 'shop', tree: 'Fix cart' })
  expect(titleOf(session('/home/me/trees/fix2'), trees)).toEqual({ title: 'fix2', tree: '' })
})

test('advice needs both low Windows memory and a large Linux cache', () => {
  const detail = (available: number) => ({ total: 32 * GB, available }) as SystemDetail
  const linux = (cache: number) => ({ total: 16 * GB, used: 0, cache, free: 0, available: 0, swap_used: 0, swap_total: 0, cpu: null })
  expect(pressure(detail(2 * GB), linux(8 * GB))).toBe(true)
  expect(pressure(detail(2 * GB), linux(1 * GB))).toBe(false)
  expect(pressure(detail(12 * GB), linux(8 * GB))).toBe(false)
})
