import { useCallback, useEffect, useRef, useState } from 'react'
import logo from '../assets/logo.svg'
import { Icon, type IconName } from '../components/Icon'
import { Switch } from '../components/Switch'
import { currentWindow, ipc, type Library, type Look, type Settings as Values, type Wallpaper } from '../ipc'
import { isOwn, lookOf, ownWallpaper, same, withLook } from '../look'
import { t } from '../strings'
import { useBackendValue } from '../useBackendValue'
import { useGlass } from '../useGlass'
import { Row } from './settings/Row'
import { Themes } from './settings/Themes'
import { Wallpapers } from './settings/Wallpapers'
import './Settings.css'

type Tab = 'overview' | 'themes' | 'wallpapers'

const TABS: { id: Tab; icon: IconName; name: string }[] = [
  { id: 'overview', icon: 'home', name: t.overview.title },
  { id: 'themes', icon: 'theme', name: t.themes.title },
  { id: 'wallpapers', icon: 'picture', name: t.wallpapers.title },
]

function useMaximised(): boolean {
  const [maximised, setMaximised] = useState(false)
  useEffect(() => {
    const read = () => void currentWindow.isMaximized().then(setMaximised)
    read()
    const stop = currentWindow.onResized(read)
    return () => void stop.then((f) => f())
  }, [])
  return maximised
}

/** Шпалеру можуть змінити й поза Sill, тому перечитуємо, коли до вікна повертаються. */
function useLibrary() {
  const [library, setLibrary] = useState<Library | null>(null)
  const reload = useCallback(() => void ipc.wallpapers().then(setLibrary), [])
  useEffect(() => {
    reload()
    addEventListener('focus', reload)
    return () => removeEventListener('focus', reload)
  }, [reload])
  return { library, setLibrary, reload }
}

export function Settings({ settings }: { settings: Values }) {
  const [failed, setFailed] = useState('')
  const [tab, setTab] = useState<Tab>('overview')
  const maximised = useMaximised()
  useGlass(settings.blur)
  const { library, setLibrary, reload } = useLibrary()
  const update = useBackendValue(ipc.update, 'update')
  const desktopItems = useBackendValue(ipc.desktopItems, 'desktop-items')
  const [autostart, setAutostart] = useState(false)
  useEffect(() => void ipc.autostart().then(setAutostart), [])
  // Після очікування на шпалеру налаштування могли змінитися.
  const latest = useRef(settings)
  latest.current = settings
  const save = (next: Values) => {
    ipc.setSettings(next).then(
      () => setFailed(''),
      () => setFailed(t.overview.saveFailed),
    )
  }
  const change = (patch: Partial<Values>) => save({ ...latest.current, ...patch })
  const restyle = (patch: Partial<Look>, more: Partial<Values> = {}) => save({ ...withLook(latest.current, patch), ...more })
  const own = library && ownWallpaper(library, settings.ownWallpaper)
  const remember = library && isOwn(library.current) ? { ownWallpaper: library.current } : {}
  const setWallpaper = async (wallpaper: Wallpaper) => {
    try {
      await ipc.setWallpaper(wallpaper)
    } catch {
      setFailed(t.wallpapers.failed)
      return false
    }
    setLibrary((l) => l && { ...l, current: wallpaper, paused: false })
    return true
  }
  const pickWallpaper = async (wallpaper: Wallpaper) => {
    if (!(await setWallpaper(wallpaper))) return
    const accent = latest.current.accentFollows ? (await ipc.wallpaperColours(wallpaper.file))[0] : undefined
    restyle({ wallpaper, ...(accent && { accent }) }, remember)
  }
  const follow = async (accentFollows: boolean) => {
    const accent = accentFollows && library ? (await ipc.wallpaperColours(library.current.file))[0] : undefined
    restyle(accent ? { accent } : {}, { accentFollows })
  }
  /** Колір, вибраний руками чи разом із темою, важливіший за колір шпалери. */
  const pickLook = (patch: Partial<Look>) => restyle(patch, { ...(patch.accent !== undefined && { accentFollows: false }), ...(patch.wallpaper && remember) })
  const pickTheme = async (theme: Look) => {
    const { wallpaper, ...look } = lookOf(theme)
    const ready = !wallpaper || same(wallpaper, library?.current ?? null) || (await setWallpaper(wallpaper))
    pickLook({ ...look, ...(wallpaper && ready && { wallpaper }) })
  }
  const s = t.overview
  return (
    <main className="settings glass" data-maximised={maximised}>
      <div className="settings-side" data-tauri-drag-region>
        <div className="settings-brand" data-tauri-drag-region>
          <img src={logo} width={34} height={34} alt="" draggable={false} />
          {t.app}
        </div>
        {TABS.map(({ id, icon, name }) => (
          <button key={id} type="button" className="settings-nav hover" aria-current={id === tab ? 'page' : undefined} onClick={() => setTab(id)}>
            <Icon name={icon} />
            {name}
          </button>
        ))}
        <button type="button" className="settings-restore hover" onClick={() => void ipc.restoreWindows()}>
          <Icon name="undo" size={18} />
          {s.restore}
        </button>
      </div>
      <div className="settings-main">
        <h1 data-tauri-drag-region>{TABS.find((x) => x.id === tab)!.name}</h1>
        <div className="settings-caption">
          <button type="button" className="hover" aria-label={t.window.minimise} onClick={() => void currentWindow.minimize()}>
            <Icon name="min" size={18} />
          </button>
          <button type="button" className="hover" aria-label={t.window.maximise} onClick={() => void currentWindow.toggleMaximize()}>
            <Icon name="max" size={16} />
          </button>
          <button type="button" className="hover" aria-label={t.window.close} onClick={() => void currentWindow.close()}>
            <Icon name="close" size={18} />
          </button>
        </div>
        {tab === 'overview' ? (
          <>
            <Row icon="bar" name={s.panels} hint={s.panelsHint}>
              <Switch label={s.panels} on={settings.panels} onChange={(panels) => change({ panels })} />
            </Row>
            <Row icon="widgets" name={s.widgets} hint={s.widgetsHint}>
              {settings.widgets && (
                <button type="button" className="settings-button hover" onClick={() => void ipc.editDesktop(true)}>
                  {s.arrange}
                </button>
              )}
              <Switch label={s.widgets} on={settings.widgets} onChange={(widgets) => change({ widgets })} />
            </Row>
            {settings.panels && desktopItems && (
              <Row icon="desktop" name={s.systemIcons} hint={s.systemIconsHint}>
                <Switch label={s.systemIcons} on={desktopItems.filter((i) => i.id.startsWith('shell:')).length === 2} onChange={(show) => void ipc.showSystemIcons(show)} />
              </Row>
            )}
            <Row icon="display" name={s.monitor} hint={s.monitorHint}>
              <Switch label={s.monitor} on={settings.monitor} onChange={(monitor) => change({ monitor, developer: monitor && settings.developer })} />
            </Row>
            {settings.monitor && (
              <Row icon="bar" name={s.developer} hint={s.developerHint}>
                <Switch label={s.developer} on={settings.developer} onChange={(developer) => change({ developer })} />
              </Row>
            )}
            <Row icon="power" name={s.autostart} hint={s.autostartHint}>
              <Switch
                label={s.autostart}
                on={autostart}
                onChange={(on) =>
                  void ipc.setAutostart(on).then(
                    () => setAutostart(on),
                    () => setFailed(s.saveFailed),
                  )
                }
              />
            </Row>
            <Row icon="restart" name={s.updates} hint={update?.ready ? s.updateReady(update.ready) : s.updatesHint(update?.version ?? '')}>
              {update?.ready && (
                <button type="button" className="settings-button hover" onClick={() => void ipc.installUpdate()}>
                  {s.updateNow}
                </button>
              )}
              <Switch label={s.updates} on={settings.updates} onChange={(updates) => change({ updates })} />
            </Row>
            <p className="settings-note">{s.restoreHint}</p>
          </>
        ) : tab === 'themes' ? (
          library && (
            <Themes settings={settings} wallpaper={library.current} own={own} onLook={pickLook} onTheme={(x) => void pickTheme(x)} onThemes={(themes) => change({ themes })} />
          )
        ) : (
          library && (
            <Wallpapers settings={settings} library={library} onPick={(w) => void pickWallpaper(w)} onReload={reload} onAccent={(accent) => pickLook({ accent })} onFollow={(on) => void follow(on)} />
          )
        )}
        {failed && (
          <p className="settings-note" role="alert">
            {failed}
          </p>
        )}
      </div>
    </main>
  )
}
