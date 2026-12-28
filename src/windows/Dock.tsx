import { type PointerEvent, useEffect, useRef, useState } from 'react'
import { Icon } from '../components/Icon'
import { Menu, type MenuItem } from '../components/Menu'
import { type App, ipc, type Settings } from '../ipc'
import { t } from '../strings'
import { useBackendValue } from '../useBackendValue'
import { useGlass } from '../useGlass'
import { AppIcon } from './bar/Apps'
import './Dock.css'
import { isOpen, MAX_DOCK, MAX_SLOTS, moveItem, pick } from './launcher'

const ALWAYS = 4
const SLOT = 42
const ICON = 34
const DRAG_START = 6
const HIDE_DELAY = 400
const closed = async () => false

/** Активну програму клік згортає, відкриту показує, решту запускає. */
function go(app: App | undefined, id: string) {
  if (!app) void ipc.launchApp(id)
  else if (app.active !== null) void ipc.minimizeWindow(app.active)
  else void ipc.activateWindow(app.recent)
}

const markOf = (app: App | undefined) => (!app ? undefined : app.active !== null ? 'active' : 'open')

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

  const installed = catalog?.apps ?? []
  const pins = pick(installed, settings.dockPins ?? [])
  const others = open.filter((a) => !pins.some((p) => isOpen(p, a))).slice(0, MAX_SLOTS - pins.length)
  const save = (dockPins: string[]) => void ipc.setSettings({ ...settings, dockPins })
  const showMenu = (id: string, items: MenuItem[]) =>
    menu === id && (
      <div className="dock-menu">
        <Menu items={items} onDone={() => setMenu('')} />
      </div>
    )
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
      save(moveItem(pins.map((p) => p.id), drag.from, target))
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
              <Icon name="sill" size={18} />
            </button>
            {pins.length + others.length > 0 && <span className="dock-line" />}
          </>
        )}
        {pins.map((entry, i) => {
          const running = open.find((a) => isOpen(entry, a))
          const mark = markOf(running)
          return (
            <div
              key={entry.id}
              className="dock-item"
              data-shown={wide || i < ALWAYS || !!running}
              data-dragged={drag?.from === i}
              data-moving={!!drag}
              style={drag ? { transform: `translateX(${shift(i)}px)` } : undefined}
            >
              {showMenu(entry.id, [
                ...(running ? [{ label: t.dock.launch, run: () => void ipc.launchApp(entry.id) }] : []),
                { label: t.dock.unpin, run: () => save((settings.dockPins ?? []).filter((id) => id !== entry.id)) },
              ])}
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
                  go(running, entry.id)
                }}
                onContextMenu={() => setMenu(entry.id)}
              >
                <AppIcon app={entry} size={ICON} />
              </button>
              <span className="dock-mark" data-mark={mark} />
            </div>
          )
        })}
        {pins.length > 0 && others.length > 0 && <span className="dock-line" />}
        {others.map((app) => {
          const entry = installed.find((e) => isOpen(e, app))
          return (
            <div key={app.id} className="dock-item" data-shown data-moving={false}>
              {entry &&
                showMenu(app.id, [
                  { label: t.dock.launch, run: () => void ipc.launchApp(entry.id) },
                  ...(pins.length < MAX_DOCK ? [{ label: t.dock.pin, run: () => save([...(settings.dockPins ?? []), entry.id]) }] : []),
                ])}
              <button
                type="button"
                className="dock-app"
                aria-label={t.dock.running(app.name)}
                title={app.name}
                onClick={() => {
                  setMenu('')
                  go(app, app.id)
                }}
                onContextMenu={() => setMenu(app.id)}
              >
                <AppIcon app={app} size={ICON} />
              </button>
              <span className="dock-mark" data-mark={markOf(app)} />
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
