import { useEffect, useState } from 'react'
import { Icon } from '../components/Icon'
import { Segmented } from '../components/Segmented'
import { currentWindow, ipc, type Settings, type Usage, type UsageOrder } from '../ipc'
import { t } from '../strings'
import { useGlass } from '../useGlass'
import { AppIcon } from './bar/Apps'
import './Monitor.css'
import { percent, Reeds, useLoad } from './useLoad'

const EVERY = 2000
const SAMPLES = 30

const size = (bytes: number) => {
  const mb = bytes / 1024 ** 2
  return mb < 1000 ? `${Math.round(mb)} MB` : `${(mb / 1024).toFixed(1)} GB`
}

/** Згорнуте вікно нічого не вимірює. `document.hidden` у WebView2 про згортання не знає. */
function useVisible() {
  const [visible, setVisible] = useState(true)
  useEffect(() => {
    const stop = currentWindow.onResized(() => void currentWindow.isMinimized().then((minimised) => setVisible(!minimised)))
    return () => void stop.then((f) => f())
  }, [])
  return visible
}

function useApps(order: UsageOrder, on: boolean) {
  const [apps, setApps] = useState<Usage[] | null>(null)
  useEffect(() => {
    if (!on) return
    let live = true
    let timer = 0
    const read = async () => {
      const next = await ipc.processes(order)
      if (!live) return
      setApps(next)
      timer = window.setTimeout(read, EVERY)
    }
    void read()
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [order, on])
  return apps
}

export function Monitor({ settings }: { settings: Settings }) {
  const [order, setOrder] = useState<UsageOrder>(() => (new URLSearchParams(location.search).get('order') === 'memory' ? 'memory' : 'cpu'))
  const visible = useVisible()
  const { cpu, memory } = useLoad(visible)
  const apps = useApps(order, visible)
  useGlass(settings.blur)
  useEffect(() => {
    const stop = currentWindow.listen<UsageOrder>('monitor-order', (e) => setOrder(e.payload))
    const key = (e: KeyboardEvent) => e.key === 'Escape' && void currentWindow.close()
    addEventListener('keydown', key)
    return () => {
      void stop.then((f) => f())
      removeEventListener('keydown', key)
    }
  }, [])

  const m = t.monitor
  const byCpu = order === 'cpu'
  const most = Math.max(...(apps ?? []).map((a) => a[order]), Number.MIN_VALUE)
  const gb = (bytes: number, digits: number) => (bytes / 1024 ** 3).toFixed(digits)
  return (
    <main className="monitor glass" onContextMenu={(e) => e.preventDefault()}>
      <header className="monitor-head" data-tauri-drag-region>
        <h1 data-tauri-drag-region>{m.title}</h1>
        <button type="button" className="monitor-close hover" aria-label={t.window.close} onClick={() => void currentWindow.close()}>
          <Icon name="close" size={18} />
        </button>
      </header>
      <Segmented
        label={m.title}
        value={order}
        options={[
          { value: 'cpu', label: t.dashboard.cpu },
          { value: 'memory', label: t.dashboard.memory },
        ]}
        onChange={setOrder}
      />
      <div className="monitor-total">
        <span className="monitor-value num">{percent(byCpu ? cpu.at(-1) : memory?.share)}</span>
        <span className="monitor-note num">{byCpu ? m.lastMinute : memory && t.desktop.memory(gb(memory.used, 1), gb(memory.total, 0))}</span>
        {byCpu ? (
          <Reeds values={cpu} count={SAMPLES} />
        ) : (
          <div className="monitor-memory" aria-hidden="true">
            <i style={{ width: `${memory?.share ?? 0}%` }} />
          </div>
        )}
      </div>
      {apps?.length === 0 && <p className="monitor-note">{m.none}</p>}
      <ol className="monitor-apps">
        {apps?.map((a) => (
          <li key={a.id}>
            <i className="monitor-share" style={{ width: `${(a[order] / most) * 100}%` }} aria-hidden="true" />
            <span className="monitor-icon">
              <AppIcon app={a} size={24} />
            </span>
            <span className="monitor-name" title={a.name}>{m.system[a.id] ?? a.name}</span>
            <span className="num">{byCpu ? `${a.cpu.toFixed(1)}%` : size(a.memory)}</span>
          </li>
        ))}
      </ol>
    </main>
  )
}
