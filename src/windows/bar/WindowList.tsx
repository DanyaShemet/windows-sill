import { useRef } from 'react'
import { Icon } from '../../components/Icon'
import { type App, ipc } from '../../ipc'
import { t } from '../../strings'
import { AppIcon } from './Apps'
import { usePopupShift } from './usePopupShift'

/** Повний список вікон: за «+N» і для програми, картки якої не вміщаються. */
export function WindowList({ apps, onDone }: { apps: App[]; onDone: () => void }) {
  const box = useRef<HTMLDivElement>(null)
  usePopupShift(box)
  return (
    <div ref={box} className="surface window-list" data-margin={24}>
      {apps.flatMap((app) =>
        app.windows.map((w) => (
          <div key={w.id} className="window-row hover" data-active={w.id === app.active}>
            <button
              type="button"
              className="window-go"
              title={w.title}
              onClick={() => {
                onDone()
                void ipc.activateWindow(w.id)
              }}
            >
              <AppIcon app={app} size={24} />
              <span>{w.title}</span>
            </button>
            <button type="button" className="window-close hover" aria-label={t.bar.closeWindow(w.title)} onClick={() => void ipc.closeWindow(w.id)}>
              <Icon name="close" size={16} />
            </button>
          </div>
        )),
      )}
    </div>
  )
}
