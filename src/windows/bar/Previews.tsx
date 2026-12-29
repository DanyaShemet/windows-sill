import { useEffect, useRef } from 'react'
import { Icon } from '../../components/Icon'
import { type App, ipc } from '../../ipc'
import { t } from '../../strings'
import { usePopupShift } from './usePopupShift'

const SETTLED_FRAMES = 20

/** Картки вікон. Живе зображення Windows малює сама поверх `[data-window]`. */
export function Previews({ app, onDone }: { app: App; onDone: () => void }) {
  const box = useRef<HTMLDivElement>(null)
  usePopupShift(box)
  const wake = useRef(() => {})
  useEffect(() => wake.current())
  useEffect(() => {
    let frame = 0
    let last = ''
    let still = 0
    // Картка зсувається разом з іконкою, а Windows про це не знає, тому стежимо, доки рух не завершиться.
    const track = () => {
      const slots = [...box.current!.querySelectorAll<HTMLElement>('[data-window]')].map((el) => {
        const r = el.getBoundingClientRect()
        return { id: Number(el.dataset.window), x: r.x, y: r.y, width: r.width, height: r.height }
      })
      const key = JSON.stringify(slots)
      if (key === last) still += 1
      else {
        still = 0
        last = key
        void ipc.setThumbnails(slots)
      }
      frame = still < SETTLED_FRAMES ? requestAnimationFrame(track) : 0
    }
    wake.current = () => {
      still = 0
      if (!frame) track()
    }
    wake.current()
    const moved = () => wake.current()
    document.addEventListener('transitionrun', moved)
    return () => {
      cancelAnimationFrame(frame)
      document.removeEventListener('transitionrun', moved)
      wake.current = () => {}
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
