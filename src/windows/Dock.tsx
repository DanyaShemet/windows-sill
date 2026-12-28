import { type PointerEvent, useEffect, useRef, useState } from 'react'
import { Icon } from '../components/Icon'
import { Menu } from '../components/Menu'
import { ipc, type Settings } from '../ipc'
import { t } from '../strings'
import { useBackendValue } from '../useBackendValue'
import { useGlass } from '../useGlass'
import { AppIcon } from './bar/Apps'
import './Dock.css'
import { isOpen, moveItem, pick } from './launcher'

const ALWAYS = 4
const SLOT = 54
const DRAG_START = 6
const HIDE_DELAY = 400
const closed = async () => false

export function Dock({ settings }: { settings: Settings }) {
  const { covered } = useBackendValue(ipc.dockState, 'dock-state') ?? { covered: false }
  const catalog = useBackendValue(ipc.catalog, 'catalog')
  const open = useBackendValue(ipc.allApps, 'all-apps') ?? []
  const startOpen = useBackendValue(closed, 'start-open') ?? false
  const [hover, setHover] = useState(false)
  const [menu, setMenu] = useState('')
  const [drag, setDrag] = useState<{ from: number; by: number } | null>(null)
  const pressed = useRef<{ index: number; x: number } | null>(null)
  const dragged = useRef(false)
  const timer = useRef(0)
  useEffect(() => () => clearTimeout(timer.current), [])
  useGlass(settings.blur)

  const enter = () => {
    clearTimeout(timer.current)
    setHover(true)
  }
  const leave = () => {
    clearTimeout(timer.current)
    timer.current = window.setTimeout(() => {
      setHover(false)
      setMenu('')
    }, HIDE_DELAY)
  }

  const pins = pick(catalog?.apps ?? [], settings.dockPins ?? [])
  const wide = settings.dockWide || hover
  const target = drag ? Math.max(0, Math.min(pins.length - 1, drag.from + Math.round(drag.by / SLOT))) : 0
  const shift = (i: number) => {
    if (!drag) return 0
    if (i === drag.from) return drag.by
    if (i > drag.from && i <= target) return -SLOT
    return i < drag.from && i >= target ? SLOT : 0
  }
  const move = (e: PointerEvent) => {
    if (!pressed.current) return
    const by = e.clientX - pressed.current.x
    if (!dragged.current && Math.abs(by) < DRAG_START) return
    dragged.current = true
    setDrag({ from: pressed.current.index, by })
  }
  const end = (e: PointerEvent) => {
    pressed.current = null
    if (drag && e.type === 'pointerup' && target !== drag.from) {
      void ipc.setSettings({ ...settings, dockPins: moveItem(pins.map((p) => p.id), drag.from, target) })
    }
    setDrag(null)
  }

  const more = settings.dockWide ? t.dock.fewer : t.dock.all
  return (
    <div onContextMenu={(e) => e.preventDefault()}>
      {covered && <div className="dock-edge" onMouseEnter={enter} onMouseLeave={leave} />}
      <nav className="dock glass" data-margin={12} data-hidden={covered && !hover && !startOpen} aria-label={t.dock.label} onMouseEnter={enter} onMouseLeave={leave}>
        {settings.start && (
          <>
            <button type="button" className="dock-start" aria-label={t.start.label} title={t.start.label} aria-expanded={startOpen} onClick={() => void ipc.startMenu(true)}>
              <Icon name="sill" size={22} />
            </button>
            {pins.length > 0 && <span className="dock-line" />}
          </>
        )}
        {pins.map((entry, i) => {
          const running = open.filter((a) => isOpen(entry, a))
          const mark = running.some((a) => a.active !== null) ? 'active' : running.length ? 'open' : undefined
          return (
            <div
              key={entry.id}
              className="dock-item"
              data-shown={wide || i < ALWAYS}
              data-dragged={drag?.from === i}
              data-moving={!!drag}
              style={drag ? { transform: `translateX(${shift(i)}px)` } : undefined}
            >
              {menu === entry.id && (
                <div className="dock-menu">
                  <Menu
                    items={[{ label: t.dock.unpin, run: () => void ipc.setSettings({ ...settings, dockPins: (settings.dockPins ?? []).filter((id) => id !== entry.id) }) }]}
                    onDone={() => setMenu('')}
                  />
                </div>
              )}
              <button
                type="button"
                className="dock-app"
                aria-label={mark ? t.dock.running(entry.name) : entry.name}
                title={entry.name}
                onPointerDown={(e) => {
                  dragged.current = false
                  if (e.button !== 0) return
                  pressed.current = { index: i, x: e.clientX }
                  e.currentTarget.setPointerCapture(e.pointerId)
                }}
                onPointerMove={move}
                onPointerUp={end}
                onPointerCancel={end}
                onClick={() => {
                  if (dragged.current) return
                  setMenu('')
                  void ipc.launchApp(entry.id)
                }}
                onContextMenu={() => setMenu(entry.id)}
              >
                <AppIcon app={entry} size={44} />
              </button>
              <span className="dock-mark" data-mark={mark} />
            </div>
          )
        })}
        {pins.length > ALWAYS && (
          <button
            type="button"
            className="dock-more"
            aria-label={more}
            title={more}
            aria-pressed={settings.dockWide}
            onClick={() => void ipc.setSettings({ ...settings, dockWide: !settings.dockWide })}
          >
            <span />
          </button>
        )}
      </nav>
    </div>
  )
}
