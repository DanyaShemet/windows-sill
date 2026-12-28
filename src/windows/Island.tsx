import { type ReactNode, useEffect, useRef, useState } from 'react'
import { Icon, type IconName } from '../components/Icon'
import { Range } from '../components/Range'
import { type Channel, iconUrl, ipc, type Media, type Settings } from '../ipc'
import { t } from '../strings'
import { useBackendValue } from '../useBackendValue'
import { useGlass } from '../useGlass'
import { addTime, clock, type Focus, songPosition, timeLeft, toggleFocus } from './focus'
import './Island.css'

const SHADOW = 20
const CLOSE_DELAY = 300
const MIXER_EVERY = 1000
const closed = async () => false
const TABS = ['music', 'focus', 'sound'] as const
type Tab = (typeof TABS)[number]

/** Поточний час, поки `on`. */
function useTicking(on: boolean): number {
  const [now, setNow] = useState(Date.now)
  useEffect(() => {
    if (!on) return
    const tick = () => setNow(Date.now())
    tick()
    const id = setInterval(tick, 500)
    return () => clearInterval(id)
  }, [on])
  return now
}

function Cover({ media, size, radius }: { media: Media; size: number; radius: number }) {
  const style = { width: size, height: size, borderRadius: radius }
  if (media.cover) return <img className="cover" src={iconUrl(media.cover)} style={style} alt="" draggable={false} />
  return (
    <span className="cover" style={style}>
      <Icon name="music" size={Math.round(size * 0.5)} />
    </span>
  )
}

function Round({ icon, label, size, main, disabled, onClick }: { icon: IconName; label: string; size: number; main?: boolean; disabled?: boolean; onClick: () => void }) {
  return (
    <button type="button" className={main ? 'round round-main' : 'round hover'} style={{ width: size, height: size }} aria-label={label} title={label} disabled={disabled} onClick={onClick}>
      <Icon name={icon} size={Math.max(14, size / 2)} />
    </button>
  )
}

function Controls({ media, size, main }: { media: Media; size: number; main?: boolean }) {
  return (
    <span className="controls">
      <Round icon="previous" label={t.island.previous} size={size} disabled={!media.previous} onClick={() => void ipc.mediaAction('previous')} />
      <PlayButton media={media} size={size} main={main} />
      <Round icon="next" label={t.island.next} size={size} disabled={!media.next} onClick={() => void ipc.mediaAction('next')} />
    </span>
  )
}

function PlayButton({ media, size, main }: { media: Media; size: number; main?: boolean }) {
  return <Round icon={media.playing ? 'pause' : 'play'} label={media.playing ? t.island.pause : t.island.play} size={size} main={main} onClick={() => void ipc.mediaAction('toggle')} />
}

function MusicTab({ media }: { media: Media | null }) {
  const now = useTicking(!!media?.playing)
  if (!media) {
    return (
      <div className="island-empty">
        <Icon name="music" size={32} />
        <p>{t.island.nothingHint}</p>
      </div>
    )
  }
  const at = songPosition(media, media.playing ? now : media.at)
  return (
    <>
      <div className="song">
        <Cover media={media} size={92} radius={16} />
        <div className="song-text">
          <div className="song-title">{media.title}</div>
          <div className="song-artist">{media.artist}</div>
        </div>
      </div>
      {media.duration > 0 && (
        <Range label={t.island.position} value={at} max={media.duration} text={clock(at)} disabled={!media.seek} onCommit={(s) => void ipc.mediaAction({ seek: s })} />
      )}
      <div className="song-row num">
        <span>{media.duration > 0 && clock(at)}</span>
        <Controls media={media} size={44} main />
        <span>{media.duration > 0 && `-${clock(media.duration - at)}`}</span>
      </div>
    </>
  )
}

function FocusTab({ focus, now, onChange }: { focus: Focus; now: number; onChange: (f: Focus) => void }) {
  const s = t.island
  const until = focus.state === 'running' && new Date(focus.end).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })
  const title = until ? s.focusUntil(until) : focus.state === 'paused' ? s.focusPaused : focus.state === 'done' ? s.focusDone : s.focus
  const action = focus.state === 'running' ? s.pause : focus.state === 'paused' ? s.resume : s.start
  return (
    <>
      <div className="focus-title">{title}</div>
      <div className="focus-time num">{clock(Math.ceil(timeLeft(focus, now) / 1000))}</div>
      <div className="focus-row">
        <button type="button" className="pill pill-main" onClick={() => onChange(toggleFocus(focus, Date.now()))}>
          {action}
        </button>
        {focus.state !== 'idle' && (
          <>
            <button type="button" className="pill" onClick={() => onChange(addTime(focus, Date.now()))}>
              {s.addFive}
            </button>
            <button type="button" className="pill" onClick={() => onChange({ state: 'idle' })}>
              {s.reset}
            </button>
          </>
        )}
      </div>
    </>
  )
}

function SoundTab() {
  const [channels, setChannels] = useState<Channel[] | null>(null)
  useEffect(() => {
    const load = () => void ipc.mixer().then(setChannels)
    load()
    const id = setInterval(load, MIXER_EVERY)
    return () => clearInterval(id)
  }, [])
  if (!channels) return null
  if (!channels.length) {
    return (
      <div className="island-empty">
        <Icon name="sound" size={32} />
        <p>{t.island.noSound}</p>
      </div>
    )
  }
  return (
    <div className="mixer">
      {channels.map((c) => {
        const name = c.name || t.island.systemSounds
        return (
          <div key={c.id}>
            <div className="mixer-name">
              <span>{name}</span>
              <span className="num">{c.level}</span>
            </div>
            <Range label={name} value={c.level} max={100} onInput={(level) => void ipc.setAppVolume(c.id, level)} onCommit={(level) => void ipc.setAppVolume(c.id, level)} />
          </div>
        )
      })}
    </div>
  )
}

const TAB_ICONS: Record<Tab, IconName> = { music: 'music', focus: 'timer', sound: 'sound' }

export function Island({ settings }: { settings: Settings }) {
  const top = useBackendValue(ipc.dockState, 'dock-state')?.top ?? false
  const media = useBackendValue(ipc.media, 'media')
  const trayOpen = useBackendValue(closed, 'tray-open') ?? false
  const [open, setOpen] = useState(false)
  const [tab, setTab] = useState<Tab>('music')
  const [focus, setFocus] = useState<Focus>({ state: 'idle' })
  const now = useTicking(focus.state === 'running')
  const island = useRef<HTMLElement>(null)
  const timer = useRef(0)
  useGlass(settings.blur)

  useEffect(() => {
    if (focus.state !== 'running') return
    const id = setTimeout(() => setFocus({ state: 'done' }), Math.max(0, focus.end - Date.now()))
    return () => clearTimeout(id)
  }, [focus])
  useEffect(() => () => clearTimeout(timer.current), [])

  const close = () => {
    clearTimeout(timer.current)
    timer.current = window.setTimeout(() => {
      // Повзунок тягнуть далі за межі острова: закриємо, коли його відпустять.
      if (island.current?.querySelector(':active')) close()
      else setOpen(false)
    }, CLOSE_DELAY)
  }

  const timing = focus.state !== 'idle'
  const view = trayOpen ? 'mini' : open ? 'big' : top ? 'strip' : 'small'
  // Без смуги острів закривав би вікно.
  const hidden = (view === 'mini' && !media && !timing) || (top && !settings.bar)
  useEffect(() => {
    if (hidden) setOpen(false)
  }, [hidden])
  const left = clock(Math.ceil(timeLeft(focus, now) / 1000))
  const time = timing && (
    <span className="island-time num" data-done={focus.state === 'done'}>
      <Icon name="timer" size={view === 'small' ? 18 : 14} />
      {focus.state === 'done' ? t.island.focusDone : left}
    </span>
  )

  const expand = () => {
    // Скінчений таймер відкриваємо одразу на ньому, інакше незрозуміло, що закінчилося.
    if (!open) setTab(focus.state === 'done' || (!media && timing) ? 'focus' : media ? 'music' : tab)
    setOpen(true)
  }
  const pill = (cover: number, icon: number) => (
    <button type="button" className="island-open" aria-label={t.island.open} onClick={expand}>
      {media ? <Cover media={media} size={cover} radius={cover / 2} /> : !timing && <Icon name="music" size={icon} />}
      {(media || !timing) && <span className="island-title">{media?.title ?? t.island.nothing}</span>}
      {time}
      {view === 'small' && media && !timing && (
        <span className="equaliser" data-playing={media.playing} aria-hidden="true">
          <i /><i /><i /><i /><i />
        </span>
      )}
    </button>
  )

  const content: Record<typeof view, () => ReactNode> = {
    mini: () => (media ? <><Cover media={media} size={18} radius={9} /><PlayButton media={media} size={24} /></> : time),
    small: () => pill(32, 18),
    strip: () => (
      <>
        {pill(18, 14)}
        {media && <Controls media={media} size={24} />}
        {!media && timing && focus.state !== 'done' && (
          <Round icon={focus.state === 'running' ? 'pause' : 'play'} label={focus.state === 'running' ? t.island.pause : t.island.resume} size={24} onClick={() => setFocus(toggleFocus(focus, Date.now()))} />
        )}
        {!media && focus.state === 'done' && <Round icon="close" label={t.island.reset} size={24} onClick={() => setFocus({ state: 'idle' })} />}
      </>
    ),
    big: () => (
      <>
        <div className="island-tab">
          {tab === 'music' && <MusicTab media={media} />}
          {tab === 'focus' && <FocusTab focus={focus} now={focus.state === 'running' ? now : Date.now()} onChange={setFocus} />}
          {tab === 'sound' && <SoundTab />}
        </div>
        <div className="island-tabs">
          {TABS.map((x) => (
            <button key={x} type="button" className="hover" aria-label={t.island.tabs[x]} title={t.island.tabs[x]} aria-pressed={tab === x} onClick={() => setTab(x)}>
              <Icon name={TAB_ICONS[x]} />
            </button>
          ))}
        </div>
      </>
    ),
  }

  if (hidden) return null
  return (
    <section
      ref={island}
      className="surface island"
      data-theme="dark"
      data-margin={SHADOW}
      data-view={view}
      data-top={top}
      data-wide={!!media}
      aria-label={t.island.label}
      onContextMenu={(e) => e.preventDefault()}
      onMouseEnter={() => {
        clearTimeout(timer.current)
        // Над програмою розкриваємо лише кліком, щоб випадковий рух миші не закривав вікно.
        if (!top) expand()
      }}
      onMouseLeave={close}
    >
      {content[view]()}
    </section>
  )
}
