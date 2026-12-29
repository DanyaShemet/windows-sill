import { type ReactNode, useEffect, useRef, useState } from 'react'
import { Icon, type IconName } from '../components/Icon'
import { Controls, Cover, PlayButton, Round, useTicking } from '../components/Player'
import { Range } from '../components/Range'
import { type Channel, ipc, type Media, type Settings } from '../ipc'
import { t } from '../strings'
import { useBackendValue } from '../useBackendValue'
import { useGlass } from '../useGlass'
import { soundIcon } from './bar/SystemPart'
import { addTime, clock, type Focus, songPosition, timeLeft, toggleFocus } from './focus'
import './Island.css'

const SHADOW = 20
const CLOSE_DELAY = 300
const VOLUME_EVERY = 1000
const GAP = 8
/** Половина ширини згорнутого острова, як у Island.css. */
const HALF = { mini: 28, strip: 140, small: 150 }
const closed = async () => ({ open: false, left: Infinity })
const TABS = ['music', 'focus', 'sound'] as const
type Tab = (typeof TABS)[number]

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
      <button type="button" className="song" title={t.island.openPlayer} onClick={() => void ipc.openPlayer()}>
        <Cover media={media} size={92} radius={16} />
        <span className="song-text">
          <span className="song-title">{media.title}</span>
          <span className="song-artist">{media.artist}</span>
        </span>
      </button>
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

function Volume({ art, name, level, onChange }: { art: ReactNode; name: string; level: number; onChange: (level: number) => void }) {
  return (
    <div className="volume-row">
      {art}
      <div>
        <div className="volume-name">
          <span>{name}</span>
          <span className="num">{level}</span>
        </div>
        <Range label={name} value={level} max={100} onInput={onChange} onCommit={onChange} />
      </div>
    </div>
  )
}

function SoundTab({ media }: { media: Media | null }) {
  const system = useBackendValue(ipc.system, 'system')
  const [player, setPlayer] = useState<Channel | null>(null)
  useEffect(() => {
    const load = () => void ipc.playerVolume().then(setPlayer)
    load()
    const id = setInterval(load, VOLUME_EVERY)
    return () => clearInterval(id)
  }, [])
  const changePlayer = (level: number) => {
    setPlayer((p) => p && { ...p, level })
    void ipc.setPlayerVolume(level)
  }
  if (!system) return null
  const { volume } = system
  if (!volume) {
    return (
      <div className="island-empty">
        <Icon name="sound" size={32} />
        <p>{t.island.noSound}</p>
      </div>
    )
  }
  return (
    <div className="volumes">
      <Volume
        art={
          <span className="volume-icon">
            <Icon name={soundIcon(volume)} />
          </span>
        }
        name={t.island.system}
        level={volume.muted ? 0 : volume.level}
        onChange={(level) => void ipc.setVolume(level)}
      />
      {media && player && <Volume art={<Cover media={media} size={44} radius={12} />} name={player.name} level={player.level} onChange={changePlayer} />}
    </div>
  )
}

const TAB_ICONS: Record<Tab, IconName> = { music: 'music', focus: 'timer', sound: 'sound' }

export function Island({ settings }: { settings: Settings }) {
  const top = useBackendValue(ipc.dockState, 'dock-state')?.top ?? false
  const media = useBackendValue(ipc.media, 'media')
  const tray = useBackendValue(closed, 'tray-edge') ?? { open: false, left: Infinity }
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
  const folded = tray.open ? 'mini' : top ? 'strip' : 'small'
  const view = open ? 'big' : folded
  const crowded = tray.left < innerWidth / 2 + HALF[folded] + GAP
  const hidden = view === 'mini' && !media && !timing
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
    mini: () => (
      <>
        <button type="button" className="island-open" aria-label={t.island.open} onClick={expand}>
          {media ? <Cover media={media} size={18} radius={9} /> : time}
        </button>
        {media && <PlayButton media={media} size={24} />}
      </>
    ),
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
          {tab === 'sound' && <SoundTab media={media} />}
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
      data-at={crowded ? 'left' : 'center'}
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
