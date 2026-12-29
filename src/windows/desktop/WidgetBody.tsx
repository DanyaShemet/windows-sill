import { Icon } from '../../components/Icon'
import { Controls, Cover, PlayButton, useTicking } from '../../components/Player'
import { Range } from '../../components/Range'
import { type Developer, ipc, type Media, type System, type Widget } from '../../ipc'
import { t } from '../../strings'
import { formatLongDate, formatTime, useNow } from '../clock'
import { clock, songPosition } from '../focus'
import { percent, Reeds, size, type useLoad } from '../useLoad'

export interface WidgetData {
  media: Media | null
  battery: System['battery']
  load: ReturnType<typeof useLoad>
  agents: Developer | null
  /** Стіл видно. */
  active: boolean
}

function Clock({ height }: { height: number }) {
  const now = useNow()
  return (
    <div className="bare clock" data-height={height}>
      <time className="clock-time num" dateTime={now.toISOString()}>{formatTime(now)}</time>
      <div className="clock-date">{formatLongDate(now)}</div>
    </div>
  )
}

function Music({ height, media, active }: { height: number; media: Media | null; active: boolean }) {
  const now = useTicking(active && !!media?.playing && height > 1)
  if (!media) {
    return (
      <div className="glass music-none" data-margin={12}>
        <span className="cover music-none-cover" data-height={height}>
          <Icon name="music" size={height > 1 ? 32 : 22} />
        </span>
        <p>{height > 1 ? t.island.nothingHint : t.island.nothing}</p>
      </div>
    )
  }
  const names = (
    <div className="music-names">
      <div className="music-title">{media.title}</div>
      <div className="music-artist">{media.artist}</div>
    </div>
  )
  if (height === 1) {
    return (
      <div className="glass music-small" data-margin={12}>
        <Cover media={media} size={48} radius={13} />
        {names}
        <PlayButton media={media} size={44} />
      </div>
    )
  }
  const at = songPosition(media, media.playing ? now : media.at)
  if (height === 2) {
    return (
      <div className="glass music-medium" data-margin={12}>
        <Cover media={media} size={132} radius={14} />
        <div>
          {names}
          {media.duration > 0 && (
            <div className="music-line">
              <i style={{ width: `${(at / media.duration) * 100}%` }} />
            </div>
          )}
          <Controls media={media} size={44} main />
        </div>
      </div>
    )
  }
  const toggle = (icon: 'shuffle' | 'repeat', on: boolean | null, set: () => void) =>
    on === null ? (
      <span className="music-toggle" />
    ) : (
      <button type="button" className="music-toggle hover" aria-label={t.desktop[icon]} title={t.desktop[icon]} aria-pressed={on} onClick={set}>
        <Icon name={icon} />
      </button>
    )
  return (
    <div className="glass music-large" data-margin={12}>
      <div className="music-art">{media.cover ? <Cover media={media} size={336} radius={0} /> : <Icon name="music" size={56} />}</div>
      <div className="music-body">
        {names}
        {media.duration > 0 && (
          <>
            <Range label={t.island.position} value={at} max={media.duration} text={clock(at)} disabled={!media.seek} onCommit={(s) => void ipc.mediaAction({ seek: s })} />
            <div className="music-times num">
              <span>{clock(at)}</span>
              <span>-{clock(media.duration - at)}</span>
            </div>
          </>
        )}
        <div className="music-row">
          {toggle('shuffle', media.shuffle, () => void ipc.mediaAction({ shuffle: !media.shuffle }))}
          <Controls media={media} size={48} main />
          {toggle('repeat', media.repeat, () => void ipc.mediaAction({ repeat: !media.repeat }))}
        </div>
      </div>
    </div>
  )
}

function Head({ name, value }: { name: string; value: string }) {
  return (
    <div className="load-head">
      <span>{name}</span>
      <span className="load-value num">{value}</span>
    </div>
  )
}

function Cpu({ w, h, cpu }: { w: number; h: number; cpu: number[] }) {
  return (
    <div className="glass load" data-margin={12} data-height={h}>
      <Head name={w > 2 ? t.desktop.lastMinute : t.dashboard.cpu} value={percent(cpu.at(-1))} />
      {h > 1 && <Reeds values={cpu} count={w > 2 ? 30 : 12} />}
    </div>
  )
}

function Memory({ h, memory }: { h: number; memory: WidgetData['load']['memory'] }) {
  const gb = (bytes: number, digits: number) => (bytes / 1024 ** 3).toFixed(digits)
  return (
    <div className="glass load" data-margin={12} data-height={h}>
      {h > 1 && <i className="load-fill" style={{ height: `${memory?.share ?? 0}%` }} />}
      <Head name={t.dashboard.memory} value={percent(memory?.share)} />
      {h > 1 && memory && <div className="load-foot num">{t.desktop.memory(gb(memory.used, 1), gb(memory.total, 0))}</div>}
    </div>
  )
}

function Work({ load, agents }: { load: WidgetData['load']; agents: Developer | null }) {
  const cells = [
    [t.dashboard.memory, percent(load.memory?.share)],
    [t.dashboard.cpu, percent(load.cpu.at(-1))],
    [t.monitor.tabs.wsl, agents?.wsl ? size(agents.wsl.host) : '–'],
    [t.monitor.agents, agents ? agents.sessions.length : '–'],
  ]
  return (
    <div className="glass work" data-margin={12}>
      {cells.map(([name, value]) => (
        <div key={name}>
          <span className="load-value num">{value}</span>
          <span className="work-name">{name}</span>
        </div>
      ))}
    </div>
  )
}

const CELLS = 20

function Battery({ battery }: { battery: System['battery'] }) {
  const d = t.desktop
  if (!battery) return <div className="glass battery" data-margin={12}>{d.noBattery}</div>
  const left = battery.plugged ? d.plugged : battery.minutes === null ? '' : d.timeLeft(Math.floor(battery.minutes / 60), battery.minutes % 60)
  return (
    <div className="glass battery" data-margin={12}>
      <span className="load-value num">{battery.level}%</span>
      <div className="battery-cells" aria-hidden="true">
        {Array.from({ length: CELLS }, (_, i) => (
          <i key={i} data-on={i < Math.round((battery.level / 100) * CELLS)} />
        ))}
      </div>
      {left && <span className="battery-left num">{left}</span>}
    </div>
  )
}

export function WidgetBody({ widget, data }: { widget: Widget; data: WidgetData }) {
  switch (widget.kind) {
    case 'clock':
      return <Clock height={widget.h} />
    case 'music':
      return <Music height={widget.h} media={data.media} active={data.active} />
    case 'cpu':
      return <Cpu w={widget.w} h={widget.h} cpu={data.load.cpu} />
    case 'memory':
      return <Memory h={widget.h} memory={data.load.memory} />
    case 'battery':
      return <Battery battery={data.battery} />
    case 'developer':
      return <Work load={data.load} agents={data.agents} />
  }
}
