import { type KeyboardEvent, type MouseEvent, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Icon, type IconName } from '../components/Icon'
import { Menu, type MenuItem } from '../components/Menu'
import { type Entry, ipc, type RecentFile, type PowerAction, type Settings } from '../ipc'
import { t } from '../strings'
import { useBackendValue } from '../useBackendValue'
import { useGlass } from '../useGlass'
import { AppIcon } from './bar/Apps'
import { byLetter, formatUsed, isMain, MAX_DOCK, moveToGroup, pick, searchApps } from './launcher'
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
        <button key={app.id} type="button" className="start-tile hover" data-nav title={app.name} onClick={() => launch(app)} onContextMenu={(e) => onMenu(e, app)}>
          <AppIcon app={app} size={44} />
          <span>{app.name}</span>
        </button>
      ))}
    </div>
  )
}

function openFile(file: RecentFile) {
  void ipc.openFile(file.path)
  close()
}

function RecentButton({ file, now, selected }: { file: RecentFile; now: Date; selected?: boolean }) {
  return (
    <button type="button" className="start-file hover" data-nav data-selected={selected} title={file.path} onClick={() => openFile(file)}>
      <AppIcon app={file} size={32} />
      <span className="start-file-text">
        <span>{file.name}</span>
        <span>{formatUsed(file.used, now)}</span>
      </span>
    </button>
  )
}

/** Стрілки переходять до найближчої кнопки в тому напрямку. */
function step(e: KeyboardEvent<HTMLElement>) {
  const from = e.target as HTMLElement
  const direction: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }
  const [x, y] = direction[e.key] ?? [0, 0]
  if ((!x && !y) || !('nav' in from.dataset)) return
  e.preventDefault()
  const a = from.getBoundingClientRect()
  let best: HTMLElement | null = null
  let shortest = Infinity
  for (const el of e.currentTarget.querySelectorAll<HTMLElement>('[data-nav]')) {
    const b = el.getBoundingClientRect()
    const [dx, dy] = [b.left + b.width / 2 - a.left - a.width / 2, b.top + b.height / 2 - a.top - a.height / 2]
    const [along, across] = x ? [dx * x, Math.abs(dy)] : [dy * y, Math.abs(dx)]
    const distance = along + across * 3
    if (el !== from && along > 4 && distance < shortest) {
      best = el
      shortest = distance
    }
  }
  best?.focus()
  best?.scrollIntoView({ block: 'nearest' })
}

function Footer({ user, onPower }: { user: string; onPower: (e: MouseEvent) => void }) {
  const button = (icon: IconName, label: string, run: (e: MouseEvent) => void) => (
    <button type="button" className="start-round hover" data-nav aria-label={label} title={label} onClick={run}>
      <Icon name={icon} />
    </button>
  )
  const settings = (page: 'display' | 'sound' | 'all') => () => {
    void ipc.openWindowsSettings(page)
    close()
  }
  return (
    <footer className="start-footer">
      <div className="start-user">
        <span aria-hidden="true">{user.slice(0, 1).toUpperCase()}</span>
        {user}
      </div>
      {button('display', t.start.display, settings('display'))}
      {button('sound', t.start.sound, settings('sound'))}
      {button('settings', t.start.settings, settings('all'))}
      <span className="start-line" />
      {button('power', t.start.power, onPower)}
    </footer>
  )
}

export function Start({ settings }: { settings: Settings }) {
  const catalog = useBackendValue(ipc.catalog, 'catalog')
  const open = useBackendValue(closed, 'start-open') ?? false
  const [query, setQuery] = useState('')
  const [selected, setSelected] = useState(0)
  const [all, setAll] = useState(false)
  const [menu, setMenu] = useState<{ x: number; y: number; items: MenuItem[] } | null>(null)
  const pane = useRef<HTMLElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const menuBox = useRef<HTMLDivElement>(null)
  useGlass(settings.blur)

  useEffect(() => {
    if (!open) return
    setQuery('')
    setSelected(0)
    setAll(false)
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

  const showPower = (e: MouseEvent) => {
    const item = (label: string, action: PowerAction): MenuItem => ({
      label,
      run: () => {
        close()
        void ipc.power(action)
      },
    })
    const { right, top } = e.currentTarget.getBoundingClientRect()
    const items = [item(t.start.lock, 'lock'), item(t.start.sleep, 'sleep'), item(t.start.restart, 'restart'), item(t.start.shutdown, 'shutdown')]
    // Меню завширшки 190 px стає над кнопкою, правим краєм до неї.
    setMenu({ x: right - 190, y: top - 164, items })
  }

  const searching = query.trim() !== ''
  const q = query.trim().toLowerCase()
  const files = searching ? (catalog?.recent ?? []).filter((f) => f.name.toLowerCase().includes(q)).slice(0, 2) : []
  const found = searching ? searchApps(apps, query).slice(0, RESULTS - files.length) : []
  const count = found.length + files.length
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
        if (!menu) step(e)
        if (e.key !== 'Escape') return
        if (menu) setMenu(null)
        else if (all && !searching) setAll(false)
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
            if (!searching && e.key === 'ArrowDown') {
              e.preventDefault()
              pane.current!.querySelector<HTMLElement>('[data-nav]')?.focus()
            }
            if (!count) return
            const move = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0
            if (move) {
              e.preventDefault()
              setSelected((selected + move + count) % count)
            }
            if (e.key !== 'Enter') return
            const app = found[selected]
            if (app) launch(app)
            else openFile(files[selected - found.length]!)
          }}
        />
      </label>
      {searching ? (
        <div className="start-results">
          {found.map((app, i) => (
            <button key={app.id} type="button" className="start-result hover" data-selected={i === selected} onClick={() => launch(app)} onContextMenu={(e) => showMenu(e, app)}>
              <AppIcon app={app} size={38} />
              {app.name}
            </button>
          ))}
          {files.length > 0 && <h2 className="start-heading">{t.start.recent}</h2>}
          {files.map((f, i) => (
            <RecentButton key={f.path} file={f} now={now} selected={found.length + i === selected} />
          ))}
          {!count && <p className="start-empty">{t.start.nothing}</p>}
        </div>
      ) : all ? (
        <div className="start-all">
          <div className="start-top">
            <button type="button" className="start-switch hover" data-nav onClick={() => setAll(false)}>
              <Icon name="chevron" size={16} />
              {t.start.back}
            </button>
            <h2 className="start-heading">{t.start.allApps}</h2>
          </div>
          <div className="start-list">
            {byLetter(apps.filter(isMain)).map((g) => (
              <div key={g.letter} className="start-letter">
                <h3>{g.letter}</h3>
                <div>
                  {g.apps.map((app) => (
                    <button key={app.id} type="button" className="start-row hover" data-nav onClick={() => launch(app)} onContextMenu={(e) => showMenu(e, app)}>
                      <AppIcon app={app} size={28} />
                      <span>{app.name}</span>
                    </button>
                  ))}
                </div>
              </div>
            ))}
          </div>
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
            {!groups.length && <p className="start-empty">{t.start.noGroups}</p>}
            <button type="button" className="start-switch start-switch-all hover" data-nav onClick={() => setAll(true)}>
              {t.start.allApps}
              <Icon name="chevron" size={16} />
            </button>
          </div>
          <div className="start-recent">
            <h2 className="start-heading">{t.start.recent}</h2>
            {catalog?.recent.map((f) => (
              <RecentButton key={f.path} file={f} now={now} />
            ))}
            {catalog && !catalog.recent.length && <p className="start-empty">{t.start.noRecent}</p>}
          </div>
        </div>
      )}
      <Footer user={catalog?.user ?? ''} onPower={showPower} />
      {menu && (
        <div ref={menuBox} className="start-menu">
          <Menu items={menu.items} onDone={() => setMenu(null)} />
        </div>
      )}
    </section>
  )
}
