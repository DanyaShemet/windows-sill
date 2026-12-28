import { type MouseEvent, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Icon, type IconName } from '../components/Icon'
import { Menu, type MenuItem } from '../components/Menu'
import { type Entry, ipc, type PowerAction, type Settings } from '../ipc'
import { t } from '../strings'
import { useBackendValue } from '../useBackendValue'
import { useGlass } from '../useGlass'
import { AppIcon } from './bar/Apps'
import { formatUsed, MAX_DOCK, moveToGroup, pick, searchApps } from './launcher'
import './Start.css'

const RESULTS = 6
const closed = async () => false

function close() {
  void ipc.startMenu(false)
}

function launch(app: Entry) {
  void ipc.launchApp(app.id)
  close()
}

function GroupName({ name, onRename }: { name: string; onRename: (name: string) => void }) {
  const [editing, setEditing] = useState(false)
  if (!editing) {
    return (
      <h2>
        <button type="button" className="start-heading hover" title={t.start.rename} onClick={() => setEditing(true)}>
          {name}
        </button>
      </h2>
    )
  }
  return (
    <input
      className="start-heading start-rename"
      aria-label={t.start.rename}
      defaultValue={name}
      maxLength={40}
      autoFocus
      onFocus={(e) => e.currentTarget.select()}
      onBlur={(e) => {
        setEditing(false)
        const next = e.currentTarget.value.trim()
        if (next && next !== name) onRename(next)
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur()
        if (e.key === 'Escape') {
          // Без цього Escape закрив би все меню.
          e.stopPropagation()
          e.currentTarget.value = name
          e.currentTarget.blur()
        }
      }}
    />
  )
}

function Tiles({ apps, onMenu }: { apps: Entry[]; onMenu: (e: MouseEvent, app: Entry) => void }) {
  return (
    <div className="start-tiles">
      {apps.map((app) => (
        <button key={app.id} type="button" className="start-tile hover" title={app.name} onClick={() => launch(app)} onContextMenu={(e) => onMenu(e, app)}>
          <AppIcon app={app} size={44} />
          <span>{app.name}</span>
        </button>
      ))}
    </div>
  )
}

function Footer({ user }: { user: string }) {
  const [asking, setAsking] = useState<PowerAction | null>(null)
  const button = (icon: IconName, label: string, run: () => void) => (
    <button type="button" className="start-round hover" aria-label={label} title={label} onClick={run}>
      <Icon name={icon} />
    </button>
  )
  const settings = (page: 'display' | 'sound' | 'all') => () => {
    void ipc.openWindowsSettings(page)
    close()
  }
  const power = (action: PowerAction) => () => {
    close()
    void ipc.power(action)
  }
  return (
    <footer className="start-footer">
      <div className="start-user">
        <span aria-hidden="true">{user.slice(0, 1).toUpperCase()}</span>
        {user}
      </div>
      {asking ? (
        <>
          <span className="start-ask">{asking === 'restart' ? t.start.askRestart : t.start.askShutdown}</span>
          <button type="button" className="start-answer hover" autoFocus onClick={() => setAsking(null)}>
            {t.start.cancel}
          </button>
          <button type="button" className="start-answer start-confirm" onClick={power(asking)}>
            {asking === 'restart' ? t.start.restart : t.start.shutdown}
          </button>
        </>
      ) : (
        <>
          {button('sill', t.start.sill, () => {
            void ipc.showSettings()
            close()
          })}
          {button('display', t.start.display, settings('display'))}
          {button('sound', t.start.sound, settings('sound'))}
          {button('settings', t.start.settings, settings('all'))}
          <span className="start-line" />
          {button('lock', t.start.lock, power('lock'))}
          {button('moon', t.start.sleep, power('sleep'))}
          {button('restart', t.start.restart, () => setAsking('restart'))}
          {button('power', t.start.shutdown, () => setAsking('shutdown'))}
        </>
      )}
    </footer>
  )
}

export function Start({ settings }: { settings: Settings }) {
  const catalog = useBackendValue(ipc.catalog, 'catalog')
  const open = useBackendValue(closed, 'start-open') ?? false
  const [query, setQuery] = useState('')
  const [selected, setSelected] = useState(0)
  const [menu, setMenu] = useState<{ x: number; y: number; items: MenuItem[] } | null>(null)
  const pane = useRef<HTMLElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const menuBox = useRef<HTMLDivElement>(null)
  useGlass(settings.blur)

  useEffect(() => {
    if (!open) return
    setQuery('')
    setSelected(0)
    setMenu(null)
    input.current?.focus()
  }, [open])
  useEffect(() => {
    // Вікно отримує фокус уже після події про відкриття.
    const focus = () => input.current?.focus()
    addEventListener('focus', focus)
    return () => removeEventListener('focus', focus)
  }, [])
  useLayoutEffect(() => {
    const box = menuBox.current
    if (!menu || !box) return
    const outer = pane.current!.getBoundingClientRect()
    box.style.left = `${Math.min(menu.x - outer.left, outer.width - box.offsetWidth - 12)}px`
    box.style.top = `${Math.min(menu.y - outer.top, outer.height - box.offsetHeight - 12)}px`
    box.querySelector('button')?.focus()
  }, [menu])

  const apps = catalog?.apps ?? []
  const groups = settings.startGroups
  const pins = settings.dockPins ?? []
  const save = (patch: Partial<Settings>) => void ipc.setSettings({ ...settings, ...patch })

  const showMenu = (e: MouseEvent, app: Entry) => {
    e.preventDefault()
    const inside = groups.find((g) => g.apps.includes(app.id))
    const pinned = pins.includes(app.id)
    const items: MenuItem[] = []
    if (pinned) items.push({ label: t.dock.unpin, run: () => save({ dockPins: pins.filter((id) => id !== app.id) }) })
    else if (pins.length < MAX_DOCK) items.push({ label: t.dock.pin, run: () => save({ dockPins: [...pins, app.id] }) })
    groups.forEach((g, i) => {
      if (g !== inside) items.push({ label: t.start.moveTo(g.name), run: () => save({ startGroups: moveToGroup(groups, app.id, i) }) })
    })
    items.push({ label: t.start.newGroup, run: () => save({ startGroups: [...moveToGroup(groups, app.id, -1), { name: t.start.newGroupName, apps: [app.id] }] }) })
    if (inside) items.push({ label: t.start.removeFrom(inside.name), run: () => save({ startGroups: moveToGroup(groups, app.id, -1) }) })
    setMenu({ x: e.clientX, y: e.clientY, items })
  }

  const searching = query.trim() !== ''
  const results = searching ? searchApps(apps, query).slice(0, RESULTS) : []
  const now = new Date()
  return (
    <section
      ref={pane}
      className="start glass"
      data-margin={24}
      data-open={open}
      aria-label={t.start.menu}
      onContextMenu={(e) => e.preventDefault()}
      onPointerDown={(e) => {
        if (menu && !menuBox.current?.contains(e.target as Node)) setMenu(null)
      }}
      onKeyDown={(e) => {
        if (e.key !== 'Escape') return
        if (menu) setMenu(null)
        else close()
      }}
    >
      <label className="start-search">
        <Icon name="search" />
        <input
          ref={input}
          aria-label={t.start.search}
          placeholder={t.start.search}
          value={query}
          spellCheck={false}
          onChange={(e) => {
            setQuery(e.target.value)
            setSelected(0)
          }}
          onKeyDown={(e) => {
            const chosen = results[selected]
            if (!chosen) return
            const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0
            if (step) {
              e.preventDefault()
              setSelected((selected + step + results.length) % results.length)
            }
            if (e.key === 'Enter') launch(chosen)
          }}
        />
      </label>
      {searching ? (
        <div className="start-results">
          {results.map((app, i) => (
            <button key={app.id} type="button" className="start-result hover" data-selected={i === selected} onClick={() => launch(app)} onContextMenu={(e) => showMenu(e, app)}>
              <AppIcon app={app} size={38} />
              {app.name}
            </button>
          ))}
          {!results.length && <p className="start-empty">{t.start.nothing}</p>}
        </div>
      ) : (
        <div className="start-body">
          <div className="start-apps">
            {groups.map((g, i) => (
              <div key={i}>
                <GroupName name={g.name} onRename={(name) => save({ startGroups: groups.map((x, k) => (k === i ? { ...x, name } : x)) })} />
                <Tiles apps={pick(apps, g.apps)} onMenu={showMenu} />
              </div>
            ))}
            <div>
              <h2 className="start-heading">{t.start.allApps}</h2>
              <Tiles apps={apps} onMenu={showMenu} />
            </div>
          </div>
          <div className="start-recent">
            <h2 className="start-heading">{t.start.recent}</h2>
            {catalog?.recent.map((file) => (
              <button
                key={file.path}
                type="button"
                className="start-file hover"
                title={file.path}
                onClick={() => {
                  void ipc.openFile(file.path)
                  close()
                }}
              >
                <AppIcon app={file} size={32} />
                <span className="start-file-text">
                  <span>{file.name}</span>
                  <span>{formatUsed(file.used, now)}</span>
                </span>
              </button>
            ))}
            {catalog && !catalog.recent.length && <p className="start-empty">{t.start.noRecent}</p>}
          </div>
        </div>
      )}
      <Footer key={String(open)} user={catalog?.user ?? ''} />
      {menu && (
        <div ref={menuBox} className="start-menu">
          <Menu items={menu.items} onDone={() => setMenu(null)} />
        </div>
      )}
    </section>
  )
}
