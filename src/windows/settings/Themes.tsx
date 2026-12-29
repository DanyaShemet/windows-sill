import { type FormEvent, useEffect, useRef, useState } from 'react'
import { Icon } from '../../components/Icon'
import { Range } from '../../components/Range'
import { Segmented } from '../../components/Segmented'
import { Switch } from '../../components/Switch'
import type { Look, Settings, Theme, Wallpaper } from '../../ipc'
import { ACCENTS, CLOCK_FONTS, DEFAULT_LOOK, PRESETS, sameLook, saveTheme } from '../../look'
import { t } from '../../strings'
import { Row } from './Row'
import { ThemePreview } from './ThemePreview'

const s = t.themes

function CustomAccent({ value, on, onPick }: { value: string; on: boolean; onPick: (accent: string) => void }) {
  const input = useRef<HTMLInputElement>(null)
  const pick = useRef(onPick)
  pick.current = onPick
  // React називає onChange подію input, а нам потрібен остаточний вибір.
  useEffect(() => {
    const el = input.current!
    const done = () => pick.current(el.value)
    el.addEventListener('change', done)
    return () => el.removeEventListener('change', done)
  }, [])
  return (
    <label className="swatch swatch-custom" data-on={on} title={s.custom} style={on ? { background: value } : undefined}>
      <input key={value} ref={input} type="color" aria-label={s.custom} defaultValue={value} />
      {!on && <Icon name="plus" size={18} />}
    </label>
  )
}

export function Themes({ settings, wallpaper, own, onLook, onTheme, onThemes }: {
  settings: Settings
  /** Поточна шпалера. */
  wallpaper: Wallpaper
  own: Wallpaper | null
  onLook: (patch: Partial<Look>) => void
  onTheme: (look: Look) => void
  onThemes: (themes: Theme[]) => void
}) {
  const [draft, setDraft] = useState<Partial<Look>>({})
  const [name, setName] = useState<string | null>(null)
  const look: Settings = { ...settings, ...draft }
  const accent = settings.accent?.toLowerCase() ?? null
  const custom = accent !== null && !ACCENTS.some((a) => a.toLowerCase() === accent)

  const slider = (key: 'transparency' | 'radius', label: string, max: number, unit: string) => (
    <div>
      <div className="theme-value">
        <span>{label}</span>
        <span className="num">{look[key]}{unit}</span>
      </div>
      <Range
        label={label}
        value={look[key]}
        max={max}
        onInput={(v) => setDraft({ [key]: v })}
        onCommit={(v) => {
          setDraft({})
          onLook({ [key]: v })
        }}
      />
    </div>
  )

  const now = { ...settings, wallpaper }
  const card = (preset: Theme, mine: boolean) => {
    const theme = { ...preset, wallpaper: preset.wallpaper ?? own }
    const on = sameLook(theme, now)
    return (
      <div key={`${mine}-${theme.name}`} className="card" data-on={on}>
        <button type="button" className="card-pick" aria-pressed={on} title={theme.name} onClick={() => onTheme(theme)}>
          <span className="card-image">
            <ThemePreview look={theme} wallpaper={theme.wallpaper?.file ?? ''} />
          </span>
          <span className="card-name">{theme.name}</span>
        </button>
        {mine && (
          <button type="button" className="card-remove" aria-label={s.remove(theme.name)} title={s.remove(theme.name)} onClick={() => onThemes(settings.themes.filter((x) => x.name !== theme.name))}>
            <Icon name="close" size={14} />
          </button>
        )}
      </div>
    )
  }

  const save = (e: FormEvent) => {
    e.preventDefault()
    const title = name?.trim()
    if (!title) return
    onThemes(saveTheme(settings.themes, title, now))
    setName(null)
  }

  return (
    <>
      <div className="section section-first">
        <h2>{s.presets}</h2>
        {name === null ? (
          <button type="button" className="settings-button hover" onClick={() => setName(s.mine(settings.themes.length + 1))}>
            {s.save}
          </button>
        ) : (
          <form className="section-form" onSubmit={save}>
            <input className="field" aria-label={s.name} value={name} maxLength={40} autoFocus onFocus={(e) => e.target.select()} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === 'Escape' && setName(null)} />
            <button type="submit" className="settings-button settings-main-button" disabled={!name.trim()}>
              {s.saveShort}
            </button>
          </form>
        )}
      </div>
      <p className="settings-hint presets-hint">{s.presetsHint}</p>
      <div className="cards presets">
        {card({ name: s.plain, ...DEFAULT_LOOK }, false)}
        {PRESETS.map((x) => card(x, false))}
        {settings.themes.map((x) => card(x, true))}
      </div>
      <h2 className="adjust">{s.adjust}</h2>
      <div className="split">
        <div className="hero">
          <ThemePreview look={look} wallpaper={wallpaper.file} large />
        </div>
        <div className="theme-tools">
          <Segmented
            label={s.appearance}
            value={settings.appearance}
            options={[
              { value: 'system', label: s.system },
              { value: 'light', label: s.light },
              { value: 'dark', label: s.dark },
            ]}
            onChange={(appearance) => onLook({ appearance })}
          />
          <div>
            <p className="theme-label">{s.accent}</p>
            <div className="swatches" role="group" aria-label={s.accent}>
              <button type="button" className="swatch swatch-auto" aria-label={s.standard} title={s.standard} data-on={accent === null} aria-pressed={accent === null} onClick={() => onLook({ accent: null })} />
              {ACCENTS.map((a, i) => (
                <button key={a} type="button" className="swatch" aria-label={s.accents[i]} title={s.accents[i]} data-on={accent === a.toLowerCase()} aria-pressed={accent === a.toLowerCase()} style={{ background: a }} onClick={() => onLook({ accent: a })} />
              ))}
              <CustomAccent value={custom ? accent : '#47632f'} on={custom} onPick={(a) => onLook({ accent: a })} />
            </div>
          </div>
          <div>
            <p className="theme-label">{s.clock}</p>
            <div className="faces" role="group" aria-label={s.clock}>
              {CLOCK_FONTS.map((f) => (
                <button key={f} type="button" className="face num" title={f} aria-label={f} aria-pressed={settings.clockFont === f} data-clock={f} style={{ fontFamily: `'${f} Variable'` }} onClick={() => onLook({ clockFont: f })}>
                  15:54
                </button>
              ))}
            </div>
          </div>
          {slider('transparency', s.transparency, 90, '%')}
          {slider('radius', s.radius, 40, ' px')}
        </div>
      </div>
      <Row icon="blur" name={s.blur} hint={s.blurHint}>
        <Switch label={s.blur} on={settings.blur} onChange={(blur) => onLook({ blur })} />
      </Row>
    </>
  )
}
