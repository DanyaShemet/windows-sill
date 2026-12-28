import { type PointerEvent, useRef, useState } from 'react'
import { Icon } from '../../components/Icon'
import { iconUrl, ipc, type Settings, type TrayItem } from '../../ipc'
import { t } from '../../strings'

const DRAG_START = 6

function TrayIcon({ item, visible, onDrop, onDrag }: { item: TrayItem; visible: boolean; onDrop: (x: number) => void; onDrag: (on: boolean) => void }) {
  const from = useRef<number | null>(null)
  const dragged = useRef(false)
  const [shift, setShift] = useState(0)

  const move = (e: PointerEvent) => {
    if (from.current === null) return
    const by = e.clientX - from.current
    if (!dragged.current && Math.abs(by) < DRAG_START) return
    if (!dragged.current) onDrag(true)
    dragged.current = true
    setShift(by)
  }
  const end = (e: PointerEvent) => {
    if (from.current === null) return
    from.current = null
    setShift(0)
    if (dragged.current) {
      onDrag(false)
      if (e.type === 'pointerup') onDrop(e.clientX)
    }
  }
  const label = item.attention ? t.bar.needsAttention(item.tip) : item.tip
  return (
    <div className="tray-item" data-visible={visible}>
      <button
        type="button"
        className="tray-button hover"
        title={item.tip}
        aria-label={label}
        style={shift ? { transform: `translateX(${shift}px)`, transition: 'none', zIndex: 1 } : undefined}
        onPointerDown={(e) => {
          if (e.button !== 0) return
          from.current = e.clientX
          dragged.current = false
          e.currentTarget.setPointerCapture(e.pointerId)
        }}
        onPointerMove={move}
        onPointerUp={end}
        onPointerCancel={end}
        onClick={(e) => {
          if (!dragged.current) void ipc.pressTray(item.id, e.detail === 2 ? 'double' : 'left')
        }}
        onContextMenu={() => void ipc.pressTray(item.id, 'right')}
      >
        <img src={iconUrl(item.icon)} width={20} height={20} alt="" draggable={false} />
      </button>
    </div>
  )
}

export function Tray({ items, settings, open, onHover, pinned, onPin }: {
  items: TrayItem[]
  settings: Settings
  open: boolean
  onHover: (on: boolean) => void
  pinned: boolean
  onPin: () => void
}) {
  const chevron = useRef<HTMLButtonElement>(null)
  const [dragging, setDragging] = useState(false)
  const always = (item: TrayItem) => settings.trayShown.includes(item.app)
  const show = open || dragging

  const drop = (item: TrayItem, x: number) => {
    const r = chevron.current!.getBoundingClientRect()
    const shown = x > r.left + r.width / 2
    if (shown === always(item)) return
    const others = settings.trayShown.filter((a) => a !== item.app)
    void ipc.setSettings({ ...settings, trayShown: shown ? [...others, item.app] : others })
  }
  const icon = (item: TrayItem, visible: boolean) => (
    <TrayIcon key={item.id} item={item} visible={visible} onDrop={(x) => drop(item, x)} onDrag={setDragging} />
  )
  const label = pinned ? t.bar.trayHide : t.bar.trayKeep
  return (
    <div className="tray" role="group" aria-label={t.bar.tray} onMouseEnter={() => onHover(true)} onMouseLeave={() => onHover(false)}>
      {items.filter((i) => !always(i)).map((i) => icon(i, show || i.attention))}
      <button ref={chevron} type="button" className="tray-button hover" aria-label={label} title={label} aria-expanded={open} onClick={onPin}>
        <span className="tray-chevron" data-open={show}>
          <Icon name="chevron" size={18} />
        </span>
      </button>
      {items.filter(always).map((i) => icon(i, true))}
    </div>
  )
}
