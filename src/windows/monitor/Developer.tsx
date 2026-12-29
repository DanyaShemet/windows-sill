import { type ReactNode, useEffect, useState } from 'react'
import { type Developer, ipc, type Session, type SystemDetail, type Worktree, type Wsl as WslState } from '../../ipc'
import { t } from '../../strings'
import { percent, Reeds, size, type useLoad } from '../useLoad'
import { pressure, servers, titleOf } from './agents'

const share = (value: number | null | undefined) => percent(value == null ? undefined : Math.round(value))

/** Частини, що разом дають ціле. */
function Stack({ parts }: { parts: { name: string; value: number; tone: 'used' | 'cache' | 'free' }[] }) {
  const whole = parts.reduce((sum, p) => sum + p.value, 0) || 1
  return (
    <div className="stack">
      <div className="stack-bar" aria-hidden="true">
        {parts.map((p) => (
          <i key={p.name} data-tone={p.tone} style={{ width: `${(p.value / whole) * 100}%` }} />
        ))}
      </div>
      <dl className="stack-legend">
        {parts.map((p) => (
          <div key={p.name} data-tone={p.tone}>
            <dt>{p.name}</dt>
            <dd className="num">{size(p.value)}</dd>
          </div>
        ))}
      </dl>
    </div>
  )
}

export function Fact({ name, hint, children }: { name: string; hint?: string; children: ReactNode }) {
  return (
    <div className="fact">
      <div>
        <span>{name}</span>
        {hint && <span className="fact-hint">{hint}</span>}
      </div>
      <span className="num">{children}</span>
    </div>
  )
}

export function Overview({ detail, load }: { detail: SystemDetail | null; load: ReturnType<typeof useLoad> }) {
  const m = t.monitor
  if (!detail) return null
  const used = detail.total - detail.available
  const cached = Math.min(detail.cached, detail.available)
  return (
    <div className="monitor-page">
      <div className="monitor-total">
        <span className="monitor-value num">{share((used / detail.total) * 100)}</span>
        <span className="monitor-note num">{t.dashboard.memory}, {m.of(size(used), size(detail.total))}</span>
      </div>
      <Stack
        parts={[
          { name: m.inUse, value: used, tone: 'used' },
          { name: m.cached, value: cached, tone: 'cache' },
          { name: m.free, value: detail.available - cached, tone: 'free' },
        ]}
      />
      <p className="fact-hint">{m.cached}: {m.cachedHint}</p>
      <div className="facts">
        <Fact name={m.committed} hint={m.committedHint}>{m.of(size(detail.committed), size(detail.commit_limit))}</Fact>
        <Fact name={m.compressed} hint={m.compressedHint}>{detail.compressed === null ? m.unknown : size(detail.compressed)}</Fact>
        <Fact name={m.pageFile} hint={m.pageFileHint}>{detail.page_file ? m.of(size(detail.page_file.used), size(detail.page_file.total)) : m.unknown}</Fact>
        <Fact name={m.gpu}>{detail.gpu === null ? m.unknown : share(detail.gpu)}</Fact>
        <Fact name={m.video} hint={detail.video ? (detail.video.total ? m.videoOwn : m.videoShared) : undefined}>{!detail.video ? m.unknown : detail.video.total ? m.of(size(detail.video.used), size(detail.video.total)) : size(detail.video.used)}</Fact>
        <Fact name={t.dashboard.cpu} hint={m.lastMinute}>{percent(load.cpu.at(-1))}</Fact>
      </div>
      <Reeds values={load.cpu} count={30} />
    </div>
  )
}

export function Wsl({ wsl, detail }: { wsl: WslState | null; detail: SystemDetail | null }) {
  const m = t.monitor
  if (!wsl) return <p className="monitor-note">{m.wslOff}</p>
  const { linux, config } = wsl
  return (
    <div className="monitor-page">
      <div className="monitor-total">
        <span className="monitor-value num">{size(wsl.host)}</span>
        <span className="monitor-note">{m.wslHost}</span>
      </div>
      {linux && detail && pressure(detail, linux) && <p className="monitor-advice">{m.pressure(size(detail.available), size(linux.cache))}</p>}
      <h2>{m.linux}</h2>
      {linux ? (
        <>
          <Stack
            parts={[
              { name: m.linuxUsed, value: linux.used, tone: 'used' },
              { name: m.linuxCache, value: linux.cache, tone: 'cache' },
              { name: m.free, value: linux.free, tone: 'free' },
            ]}
          />
          <p className="fact-hint">{m.linuxCache}: {m.linuxCacheHint}</p>
        </>
      ) : (
        <p className="monitor-note">{m.linuxNone}</p>
      )}
      <div className="facts">
        {linux && (
          <>
            <Fact name={m.available}>{m.of(size(linux.available), size(linux.total))}</Fact>
            <Fact name={m.swap}>{m.of(size(linux.swap_used), size(linux.swap_total))}</Fact>
            <Fact name={t.dashboard.cpu}>{share(linux.cpu)}</Fact>
          </>
        )}
        <Fact name={m.limit}>{config.memory ?? m.limitDefault}</Fact>
        <Fact name={m.reclaim}>{config.reclaim ?? m.limitDefault}</Fact>
        <Fact name={m.distros}>{wsl.distros.join(', ') || m.unknown}</Fact>
      </div>
    </div>
  )
}

function ago(started: number): string {
  const minutes = Math.max(0, Math.floor((Date.now() - started) / 60_000))
  return t.desktop.timeLeft(Math.floor(minutes / 60), minutes % 60)
}

/** Теку робочого дерева знає Orca. Питаємо, коли з'являється нова сесія. */
function useWorktrees(sessions: Session[]) {
  const [trees, setTrees] = useState<Worktree[]>([])
  const key = sessions.map((s) => s.id).sort().join()
  useEffect(() => {
    if (key) void ipc.worktrees().then(setTrees)
  }, [key])
  return trees
}

export function Agents({ state }: { state: Developer }) {
  const m = t.monitor
  const { sessions } = state
  const trees = useWorktrees(sessions)
  const mcp = servers(sessions)
  const cpu = (value: number | null) => (value === null ? '–' : `${value.toFixed(1)}%`)
  return (
    <div className="monitor-page">
      <div className="monitor-total">
        <span className="monitor-value num">{size(sessions.reduce((sum, s) => sum + s.memory, 0))}</span>
        <span className="monitor-note">{m.sessions(sessions.length)}</span>
      </div>
      {sessions.length === 0 && <p className="monitor-note">{m.noSessions}</p>}
      <div className="agents">
        {sessions.map((s) => {
          const { title, tree } = titleOf(s, trees)
          return (
            <details key={s.id} className="agent">
              <summary>
                <span className="agent-status" data-status={s.status} />
                <span className="agent-name">
                  <span title={s.path}>{title || m.noFolder}</span>
                  <span className="fact-hint">{[tree, s.place ?? 'Windows', s.status, s.started && ago(s.started)].filter(Boolean).join(' · ')}</span>
                </span>
                <span className="agent-load num">
                  <span>{size(s.memory)}</span>
                  <span className="fact-hint">{cpu(s.cpu)}</span>
                </span>
              </summary>
              <ul>
                {s.parts.map((p) => (
                  <li key={p.kind + p.name}>
                    <span className="agent-kind" data-kind={p.kind}>{m.kinds[p.kind]}</span>
                    <span className="monitor-name" title={p.name}>{p.name}{p.count > 1 && ` × ${p.count}`}</span>
                    <span className="num fact-hint">{cpu(p.cpu)}</span>
                    <span className="num agent-memory">{size(p.memory)}</span>
                  </li>
                ))}
              </ul>
            </details>
          )
        })}
      </div>
      {sessions.some((s) => s.place) && <p className="fact-hint">{m.insideWsl}</p>}
      <h2>{m.servers}</h2>
      {mcp.length === 0 && <p className="monitor-note">{m.noServers}</p>}
      <div className="facts">
        {mcp.map((s) => (
          <div key={s.name} className="fact">
            <div>
              <span className="monitor-name" title={s.name}>{s.name}</span>
              <span className="fact-hint">{m.copies(s.copies)} {m.inSessions(s.sessions)}</span>
            </div>
            {s.sessions > 1 && <span className="agent-kind">{m.repeated}</span>}
            <span className="num">{size(s.memory)}</span>
          </div>
        ))}
      </div>
      <p className="fact-hint">{m.guess}</p>
    </div>
  )
}
