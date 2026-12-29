import type { Session, SystemDetail, Worktree, Wsl } from '../../ipc'

const GB = 1024 ** 3

/** Windows бракує пам'яті, а Linux тримає помітний кеш, який може віддати. */
export const pressure = (detail: SystemDetail, linux: NonNullable<Wsl['linux']>) => detail.available < detail.total * 0.15 && linux.cache > 2 * GB

export interface Server {
  name: string
  copies: number
  sessions: number
  memory: number
}

/** Однакові сервери всіх сесій разом, найбільші перші. */
export function servers(sessions: Session[]): Server[] {
  const out = new Map<string, Server>()
  for (const session of sessions) {
    for (const p of session.parts) {
      if (p.kind !== 'mcp') continue
      const s = out.get(p.name) ?? { name: p.name, copies: 0, sessions: 0, memory: 0 }
      out.set(p.name, { ...s, copies: s.copies + p.count, sessions: s.sessions + 1, memory: s.memory + p.memory })
    }
  }
  return [...out.values()].sort((a, b) => b.memory - a.memory)
}

/** `D:\a` і `D:/a` однакові, а `\\wsl.localhost\Ubuntu\home` у самому Linux є `/home`. */
const plain = (path: string) =>
  path
    .replaceAll('\\', '/')
    .replace(/^\/\/wsl(\.localhost|\$)\/[^/]+/i, '')
    .replace(/\/+$/, '')
    .toLowerCase()

/** Назва репозиторію й робочого дерева з Orca, а без неї остання тека шляху. */
export function titleOf(session: Session, trees: Worktree[]): { title: string; tree: string } {
  const path = plain(session.path)
  const own = trees
    .filter((w) => w.path && (path === plain(w.path) || path.startsWith(`${plain(w.path)}/`)))
    .sort((a, b) => b.path.length - a.path.length)[0]
  const folder = session.path.split(/[\\/]/).filter(Boolean).at(-1) ?? ''
  if (!own?.repo) return { title: folder, tree: '' }
  return { title: own.repo, tree: own.name === own.repo ? '' : own.name }
}
