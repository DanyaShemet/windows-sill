import { useEffect, useRef, useState } from 'react'
import { type App, iconUrl, ipc } from '../../ipc'
import { t } from '../../strings'
import { useBackendValue } from '../../useBackendValue'
import { Previews } from './Previews'
import { WindowList } from './WindowList'

const VISIBLE = 7
const MAX_CARDS = 5
const ALL = ' all'
const OPEN_DELAY = 140
const CLOSE_DELAY = 220

function go(app: App) {
  // Клік по активній програмі згортає її активне вікно.
  if (app.active !== null) void ipc.minimizeWindow(app.active)
  else void ipc.activateWindow(app.recent)
}

export function AppIcon({ app, size }: { app: Pick<App, 'name' | 'icon'>; size: number }) {
  return app.icon ? <img src={iconUrl(app.icon)} width={size} height={size} alt="" draggable={false} /> : <span className="app-letter">{app.name.slice(0, 1)}</span>
}

export function Apps() {
  const apps = useBackendValue(ipc.apps, 'apps') ?? []
  const [open, setOpen] = useState('')
  const timer = useRef(0)
  useEffect(() => () => clearTimeout(timer.current), [])

  const later = (id: string) => {
    clearTimeout(timer.current)
    // Між сусідніми іконками картки перемикаються одразу.
    timer.current = window.setTimeout(() => setOpen(id), id ? (open ? 0 : OPEN_DELAY) : CLOSE_DELAY)
  }
  const now = (id: string) => {
    clearTimeout(timer.current)
    setOpen(id)
  }

  if (!apps.length) return <span className="apps-empty">{t.bar.desktop}</span>
  const shown = apps.slice(0, VISIBLE)
  const rest = apps.length - shown.length
  return (
    <div className="apps" role="group" aria-label={t.bar.openApps} onKeyDown={(e) => e.key === 'Escape' && now('')}>
      {shown.map((app) => {
        const active = app.windows.find((w) => w.id === app.active)
        return (
          <div key={app.id} className="app" onMouseEnter={() => later(app.id)} onMouseLeave={() => later('')}>
            <button
              type="button"
              className="app-button"
              data-open={open === app.id}
              aria-label={app.name}
              aria-pressed={!!active}
              onClick={() => {
                now('')
                go(app)
              }}
            >
              <AppIcon app={app} size={24} />
              {active && <span className="app-title">{active.title}</span>}
            </button>
            {app.windows.length > 1 && (
              <span className="app-many" aria-hidden="true">
                <i />
                <i />
              </span>
            )}
            {open === app.id && (
              <div className="popup">
                {app.windows.length > MAX_CARDS ? <WindowList apps={[app]} onDone={() => now('')} /> : <Previews app={app} onDone={() => now('')} />}
              </div>
            )}
          </div>
        )
      })}
      {rest > 0 && (
        <div className="app" onMouseLeave={() => later('')} onMouseEnter={() => open === ALL && now(ALL)}>
          <button type="button" className="app-button" data-open={open === ALL} aria-label={t.bar.allWindows} aria-expanded={open === ALL} onClick={() => now(open === ALL ? '' : ALL)}>
            +{rest}
          </button>
          {open === ALL && (
            <div className="popup">
              <WindowList apps={apps} onDone={() => now('')} />
            </div>
          )}
        </div>
      )}
    </div>
  )
}
