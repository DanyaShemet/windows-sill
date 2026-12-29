import { type Look, wallpaperUrl } from '../../ipc'
import { isDark, lookStyle } from '../../look'
import { formatTime, useNow } from '../clock'

/** Зменшений стіл: шпалера, годинник, віджети й док у кольорах теми. */
export function ThemePreview({ look, wallpaper, large }: { look: Look; wallpaper: string; large?: boolean }) {
  const now = useNow()
  const radius = `${(look.radius / 1440) * 100}cqw`
  return (
    <div className="preview" data-theme={isDark(look) ? 'dark' : 'light'} data-clock={look.clockFont} style={lookStyle(look)} aria-hidden="true">
      {wallpaper && <img src={wallpaperUrl(wallpaper, large ? 960 : 320)} alt="" draggable={false} loading="lazy" />}
      <div className="preview-desk" style={{ '--r': radius } as React.CSSProperties}>
        <span className="preview-time clock-time num">{formatTime(now)}</span>
        <span className="preview-music">
          <i />
          <b />
          <b />
        </span>
        <span className="preview-load">
          <i /><i /><i /><i /><i />
        </span>
        <span className="preview-memory" />
        <span className="preview-dock">
          <i /><b /><b /><b /><b />
        </span>
      </div>
    </div>
  )
}
