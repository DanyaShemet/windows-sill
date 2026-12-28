import { useEffect, useRef } from 'react'
import { Icon } from '../../components/Icon'
import { type App, ipc } from '../../ipc'
import { t } from '../../strings'
import { usePopupShift } from './usePopupShift'

/** Картки вікон. Живе зображення Windows малює сама поверх `[data-window]`. */
export function Previews({ app, onDone }: { app: App; onDone: () => void }) {
  const box = useRef<HTMLDivElement>(null)
  usePopupShift(box)
  useEffect(() => {
    let frame = 0
    let last = ''
    // Картка зсувається разом з іконкою, а Windows про це не знає, тому стежимо, поки вона відкрита.
    const track = () => {
      const slots = [...box.current!.querySelectorAll<HTMLElement>('[data-window]')].map((el) => {
        const r = el.getBoundingClientRect()
        return { id: Number(el.dataset.window), x: r.x, y: r.y, width: r.width, height: r.height }
      })
      const key = JSON.stringify(slots)
      if (key !== last) void ipc.setThumbnails(slots)
      last = key
      frame = requestAnimationFrame(track)
    }
    track()
    return () => {
      cancelAnimationFrame(frame)
      void ipc.setThumbnails([])
    }
  }, [])

  return (
    <div ref={box} className="surface previews" data-margin={24}>
      {app.windows.map((w) => (
        <div key={w.id} className="preview hover">
          <button
            type="button"
            className="preview-go"
            onClick={() => {
              onDone()
              void ipc.activateWindow(w.id)
            }}
          >
            <span className="preview-title">{w.title}</span>
            <span className="preview-image">
              <span data-window={w.id} />
            </span>
          </button>
          <button type="button" className="preview-close hover" aria-label={t.bar.closeWindow(w.title)} onClick={() => void ipc.closeWindow(w.id)}>
            <Icon name="close" size={16} />
          </button>
        </div>
      ))}
    </div>
  )
}
