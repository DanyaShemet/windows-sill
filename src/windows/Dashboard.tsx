import { useEffect, useState } from 'react'
import { Icon, type IconName } from '../components/Icon'
import { Range } from '../components/Range'
import { ipc, type Quick, type QuickToggle, type Settings } from '../ipc'
import { t } from '../strings'
import { useBackendValue } from '../useBackendValue'
import { useGlass } from '../useGlass'
import { soundIcon } from './bar/SystemPart'
import { useNow } from './clock'
import './Dashboard.css'
import { monthCells } from './focus'

const SHADOW = 16
const LOAD_EVERY = 1500
const SAMPLES = 12
const closed = async () => false
const month = new Intl.DateTimeFormat('en-US', { month: 'long' })

function Toggle({ icon, name, on, onClick, onMore }: { icon: IconName; name: string; on: boolean | null; onClick: () => void; onMore?: () => void }) {
  return (
    <button type="button" className="quick" aria-pressed={on ?? false} disabled={on === null} title={on === null ? t.dashboard.unavailable(name) : undefined} onClick={onClick} onContextMenu={onMore}>
      <Icon name={icon} />
      {name}
    </button>
  )
}

export function Dashboard({ settings }: { settings: Settings }) {
  const open = useBackendValue(closed, 'dashboard-open') ?? false
  const solid = useBackendValue(ipc.dockState, 'dock-state')?.top ?? false
  const volume = useBackendValue(ipc.system, 'system')?.volume
  const [quick, setQuick] = useState<Quick | null>(null)
  const [cpu, setCpu] = useState<number[]>([])
  const now = useNow()
  useGlass(settings.blur)

  useEffect(() => {
    if (!open) return
    let live = true
    let timer = 0
    const load = async () => {
      const q = await ipc.quick()
      if (!live) return
      setQuick(q)
      if (q.cpu !== null) setCpu((old) => [...old, q.cpu!].slice(-SAMPLES))
      timer = window.setTimeout(load, LOAD_EVERY)
    }
    setCpu([])
    void load()
    const key = (e: KeyboardEvent) => e.key === 'Escape' && void ipc.dashboard(false)
    addEventListener('keydown', key)
    return () => {
      live = false
      clearTimeout(timer)
      removeEventListener('keydown', key)
    }
  }, [open])

  const flip = (toggle: QuickToggle) => {
    if (!quick) return
    const on = !quick[toggle]
    setQuick({ ...quick, [toggle]: on })
    // Невдача: повертаємо те, що насправді.
    void ipc.setQuick(toggle, on).catch(() => ipc.quick().then(setQuick))
  }
  const dark = settings.appearance === 'dark' || (settings.appearance === 'system' && matchMedia('(prefers-color-scheme: dark)').matches)
  const percent = (value: number | null | undefined) => (value === null || value === undefined ? '–' : `${value}%`)
  const d = t.dashboard
  const today = now.getDate()
  return (
    <section className="glass dashboard" data-solid={solid} data-open={open} data-margin={SHADOW} aria-label={d.label} onContextMenu={(e) => e.preventDefault()}>
      <div className="quicks">
        <Toggle icon="wifi" name={d.wifi} on={quick?.wifi ?? null} onClick={() => flip('wifi')} onMore={() => void ipc.openWindowsSettings('wifi')} />
        <Toggle icon="bluetooth" name={d.bluetooth} on={quick?.bluetooth ?? null} onClick={() => flip('bluetooth')} onMore={() => void ipc.openWindowsSettings('bluetooth')} />
        <Toggle icon="timer" name={d.focus} on={quick?.focus ?? null} onClick={() => flip('focus')} />
        <Toggle icon="moon" name={d.dark} on={dark} onClick={() => void ipc.setSettings({ ...settings, appearance: dark ? 'light' : 'dark' })} />
      </div>
      <div>
        <h2>{month.format(now)}</h2>
        <div className="month num">
          {d.weekdays.map((w) => (
            <span key={w} className="month-weekday">{w}</span>
          ))}
          {monthCells(now).map((n, i) => (
            <span key={i}>{n && <span className="month-day" aria-current={n === today ? 'date' : undefined}>{n}</span>}</span>
          ))}
        </div>
      </div>
      <div className="meters">
        <div>
          <div className="meter-name">
            <span>{d.cpu}</span>
            <span className="num">{percent(cpu.at(-1))}</span>
          </div>
          <div className="cpu" aria-hidden="true">
            {Array.from({ length: SAMPLES }, (_, i) => (
              <span key={i}>
                <i style={{ height: `${cpu[i - SAMPLES + cpu.length] ?? 0}%` }} />
              </span>
            ))}
          </div>
        </div>
        <div>
          <div className="meter-name">
            <span>{d.memory}</span>
            <span className="num">{percent(quick?.memory)}</span>
          </div>
          <div className="memory" aria-hidden="true">
            <i style={{ height: `${quick?.memory ?? 0}%` }} />
          </div>
        </div>
      </div>
      {volume ? (
        <div className="volume">
          <Icon name={soundIcon(volume)} />
          <Range label={d.volume} value={volume.muted ? 0 : volume.level} max={100} onInput={(level) => void ipc.setVolume(level)} />
          <span className="num">{volume.muted ? 0 : volume.level}</span>
        </div>
      ) : (
        <p className="volume-none">{d.noSound}</p>
      )}
    </section>
  )
}
