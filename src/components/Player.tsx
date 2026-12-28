import { useEffect, useState } from 'react'
import { iconUrl, ipc, type Media } from '../ipc'
import { t } from '../strings'
import { Icon, type IconName } from './Icon'
import './Player.css'

/** Поточний час, поки `on`. */
export function useTicking(on: boolean): number {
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

export function Cover({ media, size, radius }: { media: Media; size: number; radius: number }) {
  const style = { width: size, height: size, borderRadius: radius }
  if (media.cover) return <img className="cover" src={iconUrl(media.cover)} style={style} alt="" draggable={false} />
  return (
    <span className="cover" style={style}>
      <Icon name="music" size={Math.round(size * 0.5)} />
    </span>
  )
}

export function Round({ icon, label, size, main, disabled, onClick }: { icon: IconName; label: string; size: number; main?: boolean; disabled?: boolean; onClick: () => void }) {
  return (
    <button type="button" className={main ? 'round round-main' : 'round hover'} style={{ width: size, height: size }} aria-label={label} title={label} disabled={disabled} onClick={onClick}>
      <Icon name={icon} size={Math.max(14, size / 2)} />
    </button>
  )
}

export function Controls({ media, size, main }: { media: Media; size: number; main?: boolean }) {
  return (
    <span className="controls">
      <Round icon="previous" label={t.island.previous} size={size} disabled={!media.previous} onClick={() => void ipc.mediaAction('previous')} />
      <PlayButton media={media} size={size} main={main} />
      <Round icon="next" label={t.island.next} size={size} disabled={!media.next} onClick={() => void ipc.mediaAction('next')} />
    </span>
  )
}

export function PlayButton({ media, size, main }: { media: Media; size: number; main?: boolean }) {
  return <Round icon={media.playing ? 'pause' : 'play'} label={media.playing ? t.island.pause : t.island.play} size={size} main={main} onClick={() => void ipc.mediaAction('toggle')} />
}
