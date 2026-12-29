import { useEffect, useRef, useState } from 'react'
import { Icon, type IconName } from '../components/Icon'
import { Range } from '../components/Range'
import { ipc, type MonitorView, type Quick, type QuickToggle, type Settings } from '../ipc'
import { t } from '../strings'
import { useBackendValue } from '../useBackendValue'
import { useGlass } from '../useGlass'
import { soundIcon } from './bar/SystemPart'
import { useNow } from './clock'
import './Dashboard.css'
import { monthDays } from './focus'
import { percent, Reeds, useLoad } from './useLoad'

const SHADOW = 16
const QUICK_EVERY = 1500
const SAMPLES = 12
const closed = async () => false
const month = new Intl.DateTimeFormat('en-US', { month: 'long' })
const monthYear = new Intl.DateTimeFormat('en-US', { month: 'long', year: 'numeric' })
/** Прокрутка на стільки гортає місяць: тачпад надсилає багато дрібних подій. */
const WHEEL = 60

function Toggle({ icon, name, on, onClick, onMore }: { icon: IconName; name: string; on: boolean | null; onClick: () => void; onMore?: () => void }) {
  return (
    <button type="button" className="quick" aria-pressed={on ?? false} disabled={on === null} title={on === null ? t.dashboard.unavailable(name) : undefined} onClick={onClick} onContextMenu={onMore}>
      <Icon name={icon} />
      {name}
    </button>
  )
}

function Calendar({ now }: { now: Date }) {
  const [shift, setShift] = useState(0)
  const wheel = useRef(0)
  const d = t.dashboard
  const days = monthDays(now, shift)
  const shown = days[10]!
  const name = (shown.getFullYear() === now.getFullYear() ? month : monthYear).format(shown)
  return (
    <div
      onWheel={(e) => {
        wheel.current += e.deltaY
        if (Math.abs(wheel.current) < WHEEL) return
        setShift(shift + Math.sign(wheel.current))
        wheel.current = 0
      }}
    >
      <div className="month-head">
        <button type="button" className="month-name hover" title={d.today} aria-label={`${name}. ${d.today}`} onClick={() => setShift(0)}>
          {name}
        </button>
        <button type="button" className="month-step hover" aria-label={d.previousMonth} title={d.previousMonth} onClick={() => setShift(shift - 1)}>
          <Icon name="chevron" size={18} />
        </button>
        <button type="button" className="month-step hover" aria-label={d.nextMonth} title={d.nextMonth} onClick={() => setShift(shift + 1)}>
          <span className="month-forward">
            <Icon name="chevron" size={18} />
          </span>
        </button>
      </div>
      <div className="month num">
        {d.weekdays.map((w) => (
          <span key={w} className="month-weekday">{w}</span>
        ))}
        {days.map((day) => (
          <span key={day.getTime()}>
            <span className="month-day" data-other={day.getMonth() !== shown.getMonth()} aria-current={day.toDateString() === now.toDateString() ? 'date' : undefined}>
              {day.getDate()}
            </span>
          </span>
        ))}
      </div>
    </div>
  )
}

export function Dashboard({ settings }: { settings: Settings }) {
  const open = useBackendValue(closed, 'dashboard-open') ?? false
  const solid = useBackendValue(ipc.dockState, 'dock-state')?.top ?? false
  const volume = useBackendValue(ipc.system, 'system')?.volume
  const [quick, setQuick] = useState<Quick | null>(null)
  const { cpu, memory } = useLoad(open)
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
      timer = window.setTimeout(load, QUICK_EVERY)
    }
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
  const d = t.dashboard
  const meter = (view: MonitorView) => ({
    type: 'button' as const,
    className: 'meter',
    disabled: !settings.monitor,
    title: settings.monitor ? t.monitor.open : undefined,
    onClick: () => {
      void ipc.dashboard(false)
      void ipc.showMonitor(view)
    },
  })
  return (
    <section className="glass dashboard" data-solid={solid} data-open={open} data-margin={SHADOW} aria-label={d.label} onContextMenu={(e) => e.preventDefault()}>
      <div className="quicks">
        <Toggle icon="wifi" name={d.wifi} on={quick?.wifi ?? null} onClick={() => flip('wifi')} onMore={() => void ipc.openWindowsSettings('wifi')} />
        <Toggle icon="bluetooth" name={d.bluetooth} on={quick?.bluetooth ?? null} onClick={() => flip('bluetooth')} onMore={() => void ipc.openWindowsSettings('bluetooth')} />
        <Toggle icon="timer" name={d.focus} on={quick?.focus ?? null} onClick={() => flip('focus')} />
        <Toggle icon="moon" name={d.dark} on={dark} onClick={() => void ipc.setSettings({ ...settings, appearance: dark ? 'light' : 'dark' })} />
      </div>
      {/* Щоразу відкривається на поточному місяці. */}
      <Calendar key={String(open)} now={now} />
      <div className="meters">
        <button {...meter('cpu')}>
          <div className="meter-name">
            <span>{d.cpu}</span>
            <span className="num">{percent(cpu.at(-1))}</span>
          </div>
          <Reeds values={cpu} count={SAMPLES} />
        </button>
        <button {...meter('memory')}>
          <div className="meter-name">
            <span>{d.memory}</span>
            <span className="num">{percent(memory?.share)}</span>
          </div>
          <div className="memory" aria-hidden="true">
            <i style={{ height: `${memory?.share ?? 0}%` }} />
          </div>
        </button>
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
