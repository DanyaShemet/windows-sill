import { useEffect, useState } from 'react'
import { Icon } from '../components/Icon'
import { Segmented } from '../components/Segmented'
import { currentWindow, ipc, type MonitorView, type Settings, type UsageOrder } from '../ipc'
import { t } from '../strings'
import { useGlass } from '../useGlass'
import { usePolled } from '../usePolled'
import './Monitor.css'
import { Apps } from './monitor/Apps'
import { Agents, Overview, Wsl } from './monitor/Developer'
import { useLoad } from './useLoad'

type Tab = keyof typeof t.monitor.tabs

const DETAIL_EVERY = 2000
const DEVELOPER_EVERY = 5000
const TABS = Object.entries(t.monitor.tabs).map(([value, label]) => ({ value: value as Tab, label }))

/** Згорнуте вікно нічого не вимірює. `document.hidden` у WebView2 про згортання не знає. */
function useVisible() {
  const [visible, setVisible] = useState(true)
  useEffect(() => {
    const stop = currentWindow.onResized(() => void currentWindow.isMinimized().then((minimised) => setVisible(!minimised)))
    return () => void stop.then((f) => f())
  }, [])
  return visible
}

export function Monitor({ settings }: { settings: Settings }) {
  const [order, setOrder] = useState<UsageOrder>('cpu')
  const [chosen, setTab] = useState<Tab>('overview')
  const visible = useVisible()
  const load = useLoad(visible)
  const tabs = settings.developer ? TABS : TABS.filter((o) => o.value === 'overview' || o.value === 'apps')
  const tab = tabs.some((o) => o.value === chosen) ? chosen : 'overview'
  const detail = usePolled(ipc.systemDetail, DETAIL_EVERY, visible && (tab === 'overview' || tab === 'wsl'))
  const developer = usePolled(ipc.developer, DEVELOPER_EVERY, visible && (tab === 'wsl' || tab === 'agents'))
  useGlass(settings.blur)
  useEffect(() => {
    const show = (view: MonitorView) => {
      setTab(view === 'overview' ? 'overview' : 'apps')
      if (view !== 'overview') setOrder(view)
    }
    show((new URLSearchParams(location.search).get('view') as MonitorView | null) ?? 'cpu')
    const stop = currentWindow.listen<MonitorView>('monitor-view', (e) => show(e.payload))
    const key = (e: KeyboardEvent) => e.key === 'Escape' && void currentWindow.close()
    addEventListener('keydown', key)
    return () => {
      void stop.then((f) => f())
      removeEventListener('keydown', key)
    }
  }, [])

  const m = t.monitor
  return (
    <main className="monitor glass" onContextMenu={(e) => e.preventDefault()}>
      <header className="monitor-head" data-tauri-drag-region>
        <h1 data-tauri-drag-region>{m.title}</h1>
        <button type="button" className="monitor-close hover" aria-label={t.window.close} onClick={() => void currentWindow.close()}>
          <Icon name="close" size={18} />
        </button>
      </header>
      <Segmented label={m.title} value={tab} options={tabs} onChange={setTab} />
      {tab === 'overview' && <Overview detail={detail} load={load} />}
      {tab === 'wsl' && developer && <Wsl wsl={developer.wsl} detail={detail} />}
      {tab === 'agents' && developer && <Agents state={developer} />}
      {tab === 'apps' && <Apps order={order} onOrder={setOrder} load={load} on={visible} />}
    </main>
  )
}
