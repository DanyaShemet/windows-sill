import { useEffect, useState, type ReactNode } from 'react'
import logo from '../assets/logo.svg'
import { Icon, type IconName } from '../components/Icon'
import { Segmented } from '../components/Segmented'
import { Switch } from '../components/Switch'
import { currentWindow, ipc, type Settings as Values } from '../ipc'
import { t } from '../strings'
import { useGlass } from '../useGlass'
import './Settings.css'

type Tab = 'overview' | 'look'

const TABS: { id: Tab; icon: IconName; name: string }[] = [
  { id: 'overview', icon: 'home', name: t.overview.title },
  { id: 'look', icon: 'theme', name: t.overview.look },
]

function Row({ icon, name, hint, children }: { icon: IconName; name: string; hint?: string; children: ReactNode }) {
  return (
    <div className="settings-row">
      <Icon name={icon} />
      <div>
        <p className="settings-name">{name}</p>
        {hint && <p className="settings-hint">{hint}</p>}
      </div>
      {children}
    </div>
  )
}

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

export function Settings({ settings }: { settings: Values }) {
  const [failed, setFailed] = useState(false)
  const [tab, setTab] = useState<Tab>('overview')
  const maximised = useMaximised()
  useGlass(settings.blur)
  const change = (patch: Partial<Values>) => {
    ipc.setSettings({ ...settings, ...patch }).then(
      () => setFailed(false),
      () => setFailed(true),
    )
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
            <p className="settings-note">{s.restoreHint}</p>
          </>
        ) : (
          <>
            <Row icon="blur" name={s.blur} hint={s.blurHint}>
              <Switch label={s.blur} on={settings.blur} onChange={(blur) => change({ blur })} />
            </Row>
            <Row icon="moon" name={s.appearance}>
              <Segmented
                label={s.appearance}
                value={settings.appearance}
                options={[
                  { value: 'system', label: s.system },
                  { value: 'light', label: s.light },
                  { value: 'dark', label: s.dark },
                ]}
                onChange={(appearance) => change({ appearance })}
              />
            </Row>
          </>
        )}
        {failed && (
          <p className="settings-note" role="alert">
            {s.saveFailed}
          </p>
        )}
      </div>
    </main>
  )
}
