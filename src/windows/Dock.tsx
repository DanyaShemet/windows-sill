import { type PointerEvent, useEffect, useRef, useState } from 'react'
import { Icon } from '../components/Icon'
import { Menu, type MenuItem } from '../components/Menu'
import { type App, type Entry, iconUrl, ipc, type Settings } from '../ipc'
import { t } from '../strings'
import { useBackendValue } from '../useBackendValue'
import { useGlass } from '../useGlass'
import { AppIcon, Cards } from './bar/Apps'
import { useCards } from './bar/useCards'
import './Dock.css'
import { dropIndex, isOpen, MAX_DOCK, MAX_SLOTS, moveItem, pick, SLOT } from './launcher'

/** Далі закріплені виїжджають під курсором. Рахується лише місце: інакше видно було б щоразу інший набір. */
const ALWAYS = 6
const ICON = 34
const DRAG_START = 6
const HIDE_DELAY = 400
/** Меню самого дока, а не програми в ньому. */
const DOCK_MENU = ' dock'
const closed = async () => false

interface Item {
  id: string
  name: string
  icon: string | null
  /** Немає, якщо програми немає серед установлених: таку не запустити й не закріпити. */
  entry?: Entry
  running?: App
}

/** Активну програму клік згортає, відкриту показує, решту запускає. */
function go({ id, running }: Item) {
  if (!running) void ipc.launchApp(id)
  else if (running.active !== null) void ipc.minimizeWindow(running.active)
  else void ipc.activateWindow(running.recent)
}

export function Dock({ settings }: { settings: Settings }) {
  const { covered } = useBackendValue(ipc.dockState, 'dock-state') ?? { covered: false }
  const catalog = useBackendValue(ipc.catalog, 'catalog')
  const open = useBackendValue(ipc.allApps, 'all-apps') ?? []
  const badges = useBackendValue(ipc.badges, 'badges') ?? {}
  const startOpen = useBackendValue(closed, 'start-open') ?? false
  const [hover, setHover] = useState(false)
  const [menu, setMenu] = useState('')
  const [menuAt, setMenuAt] = useState(0)
  const [drag, setDrag] = useState<{ from: number; by: number } | null>(null)
  const cards = useCards()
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
  const pinned = pick(installed, settings.dockPins ?? [])
  const pins = pinned.length
  const items: Item[] = [
    ...pinned.map((entry) => ({ id: entry.id, name: entry.name, icon: entry.icon, entry, running: open.find((a) => isOpen(entry, a)) })),
    ...open
      .filter((a) => !pinned.some((p) => isOpen(p, a)))
      .slice(0, MAX_SLOTS - pins)
      .map((a) => ({ id: a.id, name: a.name, icon: a.icon, entry: installed.find((e) => isOpen(e, a)), running: a })),
  ]

  const save = (dockPins: string[]) => void ipc.setSettings({ ...settings, dockPins })
  const canPin = (item: Item | undefined) => !!item?.entry && pins < MAX_DOCK
  const active = !!drag
  const wide = settings.dockWide || hover || active
  const target = drag && (drag.from < pins || canPin(items[drag.from])) ? dropIndex(drag.from, drag.by, pins, !!items[drag.from]?.running) : null
  const shift = (i: number) => {
    if (!drag) return 0
    if (i === drag.from) return drag.by
    if (target === null) return 0
    if (i > drag.from && i <= target && i < pins) return -SLOT
    return i < drag.from && i >= target ? SLOT : 0
  }
  // Риска відступає, коли програма переходить через неї.
  const lineShift = !drag || target === null ? 0 : drag.from >= pins ? SLOT : target === pins ? -SLOT : 0
  const move = (e: PointerEvent) => {
    if (!pressed.current) return
    const by = e.clientX - pressed.current.x
    if (!dragged.current && Math.abs(by) < DRAG_START) return
    dragged.current = true
    cards.now('')
    setMenu('')
    setDrag({ from: pressed.current.index, by })
  }
  const end = (e: PointerEvent) => {
    pressed.current = null
    const entry = drag && items[drag.from]?.entry
    if (drag && entry && e.type === 'pointerup' && target !== null) {
      const ids = pinned.map((p) => p.id)
      if (target === pins && drag.from < pins) save(ids.toSpliced(drag.from, 1))
      else if (drag.from >= pins) save(ids.toSpliced(target, 0, entry.id))
      else if (target !== drag.from) save(moveItem(ids, drag.from, target))
    }
    setDrag(null)
  }

  const menuOf = (item: Item, i: number): MenuItem[] => {
    const { entry, running } = item
    const out: MenuItem[] = []
    if (entry) {
      if (running) out.push({ label: t.dock.launch, run: () => void ipc.launchApp(entry.id) })
      if (i < pins) out.push({ label: t.dock.unpin, run: () => save((settings.dockPins ?? []).filter((id) => id !== entry.id)) })
      else if (canPin(item)) out.push({ label: t.dock.pin, run: () => save([...(settings.dockPins ?? []), entry.id]) })
    }
    if (running) {
      const close = () => {
        for (const w of running.windows) void ipc.closeWindow(w.id)
      }
      out.push({ label: t.dock.close(running.windows.length), run: close })
    }
    return out
  }

  const icon = (item: Item, i: number) => {
    const { running } = item
    const actions = menu === item.id ? menuOf(item, i) : []
    const badge = running?.windows.map((w) => badges[w.id]).find(Boolean)
    const label = running ? t.dock.running(item.name) : item.name
    return (
      <div
        key={item.id}
        className="dock-item"
        data-shown={wide || i < ALWAYS || i >= pins}
        data-dragged={drag?.from === i}
        data-moving={active}
        style={drag ? { transform: `translateX(${shift(i)}px)` } : undefined}
        onMouseEnter={() => !active && cards.later(running ? item.id : '')}
        onMouseLeave={() => cards.later('')}
      >
        {actions.length > 0 ? (
          <div className="dock-popup">
            <Menu items={actions} onDone={() => setMenu('')} />
          </div>
        ) : (
          running &&
          !active &&
          cards.open === item.id && (
            <div className="dock-popup">
              <Cards app={running} onDone={() => cards.now('')} />
            </div>
          )
        )}
        <button
          type="button"
          className="dock-app"
          aria-label={badge ? `${label}, ${t.dock.news(badge.count)}` : label}
          // Над відкритою програмою вже є картка з назвою вікна.
          title={running ? undefined : item.name}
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
            cards.now('')
            go(item)
          }}
          onContextMenu={(e) => {
            e.stopPropagation()
            cards.now('')
            setMenu(item.id)
          }}
        >
          <AppIcon app={item} size={ICON} />
          {badge?.count && <span className="dock-badge num">{badge.count}</span>}
          {badge && !badge.count && <img className="dock-badge" src={iconUrl(badge.icon)} alt="" draggable={false} />}
        </button>
        <span className="dock-mark" data-mark={running && (running.active !== null ? 'active' : 'open')} />
      </div>
    )
  }

  const dockMenu: MenuItem[] = [
    { label: t.dock.taskManager, run: () => void ipc.taskManager() },
    { label: t.dock.settings, run: () => void ipc.showSettings() },
  ]
  const more = settings.dockWide ? t.dock.fewer : t.dock.all
  return (
    <div onContextMenu={(e) => e.preventDefault()}>
      {covered && <div className="dock-edge" onMouseEnter={enter} onMouseLeave={leave} />}
      <nav
        className="dock glass"
        data-margin={12}
        data-hidden={covered && !hover && !startOpen && !active}
        aria-label={t.dock.label}
        onMouseEnter={enter}
        onMouseLeave={leave}
        onContextMenu={(e) => {
          if ((e.target as Element).closest('.dock-popup')) return
          cards.now('')
          setMenuAt(e.clientX - e.currentTarget.getBoundingClientRect().left)
          setMenu(DOCK_MENU)
        }}
      >
        {menu === DOCK_MENU && (
          <div className="dock-popup dock-own-menu" style={{ left: menuAt }}>
            <Menu items={dockMenu} onDone={() => setMenu('')} />
          </div>
        )}
        <button type="button" className="dock-start" aria-label={t.start.label} title={t.start.label} aria-expanded={startOpen} onClick={() => void ipc.startMenu(true)}>
          <Icon name="start" size={18} />
        </button>
        {items.length > 0 && <span className="dock-line" />}
        {items.slice(0, pins).map(icon)}
        {pins > 0 && items.length > pins && (
          <span className="dock-line" data-moving={active} style={lineShift ? { transform: `translateX(${lineShift}px)` } : undefined} />
        )}
        {items.slice(pins).map((item, k) => icon(item, pins + k))}
        {pins > ALWAYS && (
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
