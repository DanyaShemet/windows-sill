import { emitTo } from '@tauri-apps/api/event'
import { useEffect, useRef, useState } from 'react'
import logo from '../assets/logo.svg'
import { Icon } from '../components/Icon'
import { currentWindow, ipc, type Settings } from '../ipc'
import { t } from '../strings'
import { useBackendValue } from '../useBackendValue'
import { useGlass } from '../useGlass'
import './Bar.css'
import { Apps } from './bar/Apps'
import { Relief } from './bar/Relief'
import { SystemPart } from './bar/SystemPart'
import { Tray } from './bar/Tray'
import { formatBarDate, useNow } from './clock'

const SHADOW = 12
/** Ширина видимої іконки трея, як у Bar.css. */
const TRAY_ICON = 32
const closed = async () => false

export function Bar({ settings }: { settings: Settings }) {
  const state = useBackendValue(ipc.barState, 'bar-state')
  const { solid, primary } = state ?? { solid: false, primary: false }
  // Відкриті програми основного монітора показує док.
  const showApps = state && !primary
  const tray = useBackendValue(ipc.trayItems, 'tray') ?? []
  const system = useBackendValue(ipc.system, 'system')
  const [hover, setHover] = useState(false)
  const [pinned, setPinned] = useState(false)
  const trayOpen = hover || pinned
  const dashboard = useBackendValue(closed, 'dashboard-open') ?? false
  const now = useNow()
  const bar = useRef<HTMLElement>(null)
  useGlass(settings.blur)
  useEffect(() => {
    const stop = currentWindow.listen('bar-focus', () => [...(bar.current?.querySelectorAll('button') ?? [])].find((b) => b.checkVisibility({ visibilityProperty: true }))?.focus())
    return () => void stop.then((f) => f())
  }, [])
  // Після кожної зміни: ширина блока залежить і від трея, і від системної частини.
  useEffect(() => {
    const right = bar.current?.querySelector('.bar-right')
    if (!primary || !right) return
    // Іконки ще розсуваються, тому рахуємо край, яким він стане.
    const growing = [...right.querySelectorAll<HTMLElement>('.tray-item')].reduce((sum, el) => sum + (el.dataset.visible === 'true' ? TRAY_ICON : 0) - el.getBoundingClientRect().width, 0)
    void emitTo('island', 'tray-edge', { open: trayOpen, left: right.getBoundingClientRect().left - growing })
  })
  const block = solid ? 'bar-block' : 'bar-block glass'
  const time = <time dateTime={now.toISOString()}>{formatBarDate(now)}</time>
  return (
    <nav
      ref={bar}
      className="bar"
      data-solid={solid}
      aria-label={t.bar.label}
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={(e) => {
        if (e.key !== 'Escape') return
        ;(document.activeElement as HTMLElement | null)?.blur()
        void ipc.leaveBar()
      }}
    >
      {solid && <div className="bar-strip glass" />}
      {showApps && (
        <div className={`${block} bar-left`} data-margin={SHADOW}>
          <Apps />
        </div>
      )}
      <div className={`${block} bar-right`} data-margin={SHADOW}>
        {primary && tray.length > 0 && <Tray items={tray} settings={settings} open={trayOpen} onHover={setHover} pinned={pinned} onPin={() => setPinned(!pinned)} />}
        {primary && (
          <button type="button" className="tray-button hover" aria-label={t.bar.settings} title={t.bar.settings} onClick={() => void ipc.showSettings()}>
            <img src={logo} width={20} height={20} alt="" draggable={false} />
          </button>
        )}
        {primary && settings.developer && <Relief />}
        {primary && system && <SystemPart system={system} dashboard={dashboard} />}
        {primary ? (
          <button type="button" className="bar-clock hover num" aria-expanded={dashboard} onClick={() => void ipc.dashboard(!dashboard)}>
            {time}
          </button>
        ) : (
          <span className="bar-clock num">{time}</span>
        )}
        {primary && (
          <button type="button" className="bar-desktop hover" aria-label={t.bar.showDesktop} title={t.bar.showDesktop} onClick={() => void ipc.toggleDesktop()}>
            <Icon name="desktop" />
          </button>
        )}
      </div>
    </nav>
  )
}
