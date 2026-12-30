import { useEffect, useRef, useState } from 'react'
import { type DesktopItem, iconUrl, ipc, type Settings } from '../../ipc'
import { t } from '../../strings'
import { NOTHING, select } from './select'

const OPEN_DELAY = 120
const CLOSE_DELAY = 300

export function IconPanel({ items, settings }: { items: DesktopItem[]; settings: Settings }) {
  const [hover, setHover] = useState(false)
  const timer = useRef(0)
  useEffect(() => () => clearTimeout(timer.current), [])
  const later = (on: boolean) => {
    clearTimeout(timer.current)
    timer.current = window.setTimeout(() => setHover(on), on ? OPEN_DELAY : CLOSE_DELAY)
  }
  const pinned = settings.iconsOpen
  const open = hover || pinned
  const [selection, setSelection] = useState(NOTHING)
  // Delete не має діяти на те, чого не видно.
  useEffect(() => {
    if (!open) setSelection(NOTHING)
  }, [open])
  const all = items.map((i) => i.id)
  const selected = selection.ids.filter((id) => all.includes(id))
  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      if (!open) return
      if (e.key === 'Delete' && selected.length && !e.repeat) void ipc.deleteDesktopItems(selected)
      else if (e.key === 'Escape') setSelection(NOTHING)
      else if (e.ctrlKey && e.code === 'KeyA') {
        e.preventDefault()
        setSelection({ ids: all, anchor: null })
      }
    }
    addEventListener('keydown', press)
    return () => removeEventListener('keydown', press)
  })
  const label = pinned ? t.desktop.hideIcons : t.desktop.keepIcons
  return (
    <section className="glass icons" data-open={open} data-margin={12} aria-label={t.desktop.icons} onMouseEnter={() => later(true)} onMouseLeave={() => later(false)}>
      <div className="icons-list" onClick={(e) => e.target === e.currentTarget && setSelection(NOTHING)}>
        {items.map((i) => (
          <button
            key={i.id}
            type="button"
            className="icons-item hover"
            title={i.name}
            aria-pressed={selected.includes(i.id)}
            onClick={(e) => {
              // Enter на іконці теж є кліком, але без миші.
              if (e.detail === 0) return void ipc.openFile(i.id)
              void ipc.focusDesktop()
              setSelection(select(all, selection, i.id, { ctrl: e.ctrlKey, shift: e.shiftKey }))
            }}
            onDoubleClick={() => void ipc.openFile(i.id)}
            onContextMenu={(e) => {
              e.stopPropagation()
              const ids = selected.includes(i.id) ? selected : [i.id]
              if (ids !== selected) setSelection({ ids, anchor: i.id })
              void ipc.desktopMenu(ids)
            }}
          >
            {i.icon && <img src={iconUrl(i.icon)} width={44} height={44} alt="" draggable={false} />}
            <span>{i.name}</span>
          </button>
        ))}
      </div>
      <button type="button" className="icons-pin" aria-label={label} title={label} aria-pressed={pinned} onClick={() => void ipc.setSettings({ ...settings, iconsOpen: !pinned })}>
        <span />
      </button>
    </section>
  )
}
