import { useEffect, useState } from 'react'
import { Icon } from '../../components/Icon'
import { Round } from '../../components/Player'
import { Segmented } from '../../components/Segmented'
import { Switch } from '../../components/Switch'
import { ipc, type Library, type Settings, type Wallpaper, wallpaperUrl } from '../../ipc'
import { PICTURES } from '../../look'
import { t } from '../../strings'
import { Row } from './Row'

const s = t.wallpapers

export const same = (a: Wallpaper | null, b: Wallpaper | null) => !!a && !!b && a.kind === b.kind && a.file.toLowerCase() === b.file.toLowerCase()

const fileName = (path: string) => path.slice(path.lastIndexOf('\\') + 1)

export function Wallpapers({ settings, library, onPick, onReload, onAccent, onFollow }: {
  settings: Settings
  library: Library
  onPick: (w: Wallpaper) => void
  onReload: () => void
  onAccent: (accent: string) => void
  onFollow: (on: boolean) => void
}) {
  const { current, original } = library
  const [kind, setKind] = useState(library.installed ? 'live' : current.kind)
  const [query, setQuery] = useState('')
  const [colours, setColours] = useState<string[]>([])
  useEffect(() => {
    let live = true
    void ipc.wallpaperColours(current.file).then((c) => live && setColours(c))
    return () => {
      live = false
    }
  }, [current.file])

  const live = library.items.find((i) => same({ kind: 'live', file: i.file }, current))
  const nameOf = (file: string) => (file === original ? s.original : s.builtIn[PICTURES.indexOf(file)] ?? fileName(file))
  const control = (action: Parameters<typeof ipc.controlWallpaper>[0]) => void ipc.controlWallpaper(action).then(onReload, onReload)
  const pickFile = async () => {
    const file = await ipc.pickPicture()
    if (file) onPick({ kind: 'picture', file })
  }

  const card = (w: Wallpaper, name: string, hint?: string) => (
    <div key={w.file} className="card" data-on={same(w, current)}>
      <button type="button" className="card-pick" aria-pressed={same(w, current)} title={name} onClick={() => onPick(w)}>
        <span className="card-image">
          <img src={wallpaperUrl(w.file, 320)} alt="" draggable={false} loading="lazy" />
        </span>
        <span className="card-name">{name}</span>
        {hint && <span className="card-hint">{hint}</span>}
      </button>
    </div>
  )

  const q = query.trim().toLowerCase()
  const found = library.items.filter((i) => i.title.toLowerCase().includes(q))
  const pictures = [...PICTURES, ...(original ? [original] : [])]
  // Власна картинка теж має бути в сітці, щоб видно було вибір.
  if (current.kind === 'picture' && current.file && !pictures.includes(current.file)) pictures.push(current.file)
  const open = (
    <button type="button" className="settings-button hover" onClick={() => control('open')}>
      {s.open}
    </button>
  )

  return (
    <>
      <div className="split">
        <div className="hero">
          {current.file && <img src={wallpaperUrl(current.file, 960)} alt="" draggable={false} />}
          <div className="hero-bar" data-theme="dark">
            <div>
              <p className="settings-name">{live?.title ?? nameOf(current.file)}</p>
              <p className="settings-hint">{current.kind === 'live' ? (library.paused ? s.paused : s.playing) : s.picture}</p>
            </div>
            {current.kind === 'live' && (
              <>
                <Round icon={library.paused ? 'play' : 'pause'} label={library.paused ? s.play : s.pause} size={40} onClick={() => control(library.paused ? 'play' : 'pause')} />
                <Round icon={library.muted ? 'muted' : 'sound'} label={library.muted ? s.unmute : s.mute} size={40} onClick={() => control(library.muted ? 'unmute' : 'mute')} />
              </>
            )}
          </div>
        </div>
        <div className="theme-tools">
          <Row icon="theme" name={s.follow} hint={s.followHint}>
            <Switch label={s.follow} on={settings.accentFollows} onChange={onFollow} />
          </Row>
          {colours.length > 0 && (
            <div>
              <p className="theme-label">{s.colours}</p>
              <div className="swatches" role="group" aria-label={s.colours}>
                {colours.map((c) => (
                  <button key={c} type="button" className="swatch" style={{ background: c }} aria-label={s.useColour(c)} title={s.useColour(c)} data-on={settings.accent === c} aria-pressed={settings.accent === c} onClick={() => onAccent(c)} />
                ))}
              </div>
            </div>
          )}
        </div>
      </div>
      <div className="section">
        <Segmented
          label={s.title}
          value={kind}
          options={[
            { value: 'live', label: s.live },
            { value: 'picture', label: s.pictures },
          ]}
          onChange={setKind}
        />
        {kind === 'live' && library.running && (
          <>
            <label className="field field-search">
              <Icon name="search" size={16} />
              <input type="search" placeholder={s.search} aria-label={s.search} value={query} onChange={(e) => setQuery(e.target.value)} />
            </label>
            {open}
          </>
        )}
        {kind === 'picture' && (
          <button type="button" className="settings-button hover" onClick={() => void pickFile()}>
            {s.choose}
          </button>
        )}
      </div>
      {kind === 'picture' ? (
        <div className="cards">{pictures.map((file) => card({ kind: 'picture', file }, nameOf(file)))}</div>
      ) : !library.running ? (
        <div className="settings-empty">
          <p>{library.installed ? s.notRunning : s.notInstalled}</p>
          {library.installed && open}
        </div>
      ) : found.length ? (
        <div className="cards">{found.map((i) => card({ kind: 'live', file: i.file }, i.title, s.kinds[i.kind] ?? i.kind))}</div>
      ) : (
        <p className="settings-empty">{library.items.length ? s.nothing(query.trim()) : s.none}</p>
      )}
    </>
  )
}
