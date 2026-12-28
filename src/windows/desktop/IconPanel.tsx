import { useEffect, useRef, useState } from 'react'
import { type DesktopItem, iconUrl, ipc, type Settings } from '../../ipc'
import { t } from '../../strings'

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
  const label = pinned ? t.desktop.hideIcons : t.desktop.keepIcons
  return (
    <section className="glass icons" data-open={hover || pinned} data-margin={12} aria-label={t.desktop.icons} onMouseEnter={() => later(true)} onMouseLeave={() => later(false)}>
      <div className="icons-list">
        {items.map((i) => (
          <button
            key={i.id}
            type="button"
            className="icons-item hover"
            title={i.name}
            onClick={() => void ipc.openFile(i.id)}
            onContextMenu={(e) => {
              e.stopPropagation()
              void ipc.desktopMenu(i.id)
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
