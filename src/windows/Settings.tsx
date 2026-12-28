import { useEffect, useState, type ReactNode } from 'react'
import logo from '../assets/logo.svg'
import { Icon, type IconName } from '../components/Icon'
import { Segmented } from '../components/Segmented'
import { Switch } from '../components/Switch'
import { currentWindow, ipc, type Settings as Values } from '../ipc'
import { t } from '../strings'
import { useGlass } from '../useGlass'
import './Settings.css'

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
        <div className="settings-nav" aria-current="page">
          <Icon name="home" />
          {s.title}
        </div>
        <button type="button" className="settings-restore hover" onClick={() => void ipc.restoreWindows()}>
          <Icon name="undo" size={18} />
          {s.restore}
        </button>
      </div>
      <div className="settings-main">
        <h1 data-tauri-drag-region>{s.title}</h1>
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
        <Row icon="bar" name={s.bar} hint={s.barHint}>
          <Switch label={s.bar} on={settings.bar} onChange={(bar) => change({ bar })} />
        </Row>
        <Row icon="island" name={s.island} hint={settings.bar ? s.islandHint : s.needsBar}>
          <Switch label={s.island} on={settings.bar && settings.island} disabled={!settings.bar} onChange={(island) => change({ island })} />
        </Row>
        <Row icon="dock" name={s.dock} hint={settings.bar ? s.dockHint : s.needsBar}>
          <Switch label={s.dock} on={settings.bar && settings.dock} disabled={!settings.bar} onChange={(dock) => change({ dock })} />
        </Row>
        <Row icon="folder" name={s.icons} hint={s.iconsHint}>
          <Switch label={s.icons} on={settings.icons} onChange={(icons) => change({ icons })} />
        </Row>
        <Row icon="widgets" name={s.widgets} hint={s.widgetsHint}>
          {settings.widgets && (
            <button type="button" className="settings-button hover" onClick={() => void ipc.editDesktop(true)}>
              {s.arrange}
            </button>
          )}
          <Switch label={s.widgets} on={settings.widgets} onChange={(widgets) => change({ widgets })} />
        </Row>
        <Row icon="blur" name={s.blur} hint={s.blurHint}>
          <Switch label={s.blur} on={settings.blur} onChange={(blur) => change({ blur })} />
        </Row>
        <Row icon="theme" name={s.appearance}>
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
        <p className="settings-note" role={failed ? 'alert' : undefined}>
          {failed ? s.saveFailed : s.restoreHint}
        </p>
      </div>
    </main>
  )
}
