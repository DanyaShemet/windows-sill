import { useEffect, useState } from 'react'
import { Icon } from '../../components/Icon'
import { ipc } from '../../ipc'
import { t } from '../../strings'
import { usePolled } from '../../usePolled'
import { size } from '../useLoad'
import './Relief.css'
import { useCards } from './useCards'

const EVERY = 5000
const SURE_FOR = 4000
const OPEN = 'relief'

/** `sure`: наслідок дії, яку треба підтвердити другим кліком. */
function Action({ name, hint, sure, label, off, run }: { name: string; hint: string; sure?: string; label: string; off?: boolean; run: () => Promise<unknown> }) {
  const [step, setStep] = useState<'ready' | 'sure' | 'working' | 'failed'>('ready')
  useEffect(() => {
    if (step !== 'sure') return
    const timer = setTimeout(() => setStep('ready'), SURE_FOR)
    return () => clearTimeout(timer)
  }, [step])
  const press = () => {
    if (sure && step !== 'sure') return setStep('sure')
    setStep('working')
    run().then(
      (done) => setStep(done === false ? 'failed' : 'ready'),
      () => setStep('failed'),
    )
  }
  const r = t.relief
  return (
    <div className="relief-row">
      <div>
        <span>{name}</span>
        <span className="relief-hint" role="status">{step === 'sure' ? sure : step === 'failed' ? r.failed : hint}</span>
      </div>
      <button type="button" className="relief-action" data-sure={step === 'sure'} disabled={off || step === 'working'} onClick={press}>
        {step === 'sure' ? r.sure : step === 'working' ? r.working : label}
      </button>
    </div>
  )
}

/** Кнопки не чекають на цифри: коли комп'ютер гальмує, ті можуть іти довго. */
function Actions() {
  const state = usePolled(ipc.developer, EVERY, true)
  const [stopped, setStopped] = useState<boolean | null>(null)
  const readWallpaper = () => ipc.wallpaperStopped().then(setStopped)
  useEffect(() => {
    void ipc.stretchBar(true)
    void readWallpaper()
    return () => void ipc.stretchBar(false)
  }, [])
  const r = t.relief
  const sessions = state?.sessions
  return (
    <div className="surface relief" role="group" aria-label={r.title} data-margin={12}>
      <h2>{r.title}</h2>
      {stopped !== null && (
        <Action name={r.wallpaper} hint={stopped ? r.wallpaperStopped : r.wallpaperHint} label={stopped ? r.resume : r.stop} run={() => ipc.controlWallpaper(stopped ? 'play' : 'stop').then(readWallpaper)} />
      )}
      <Action
        name={r.agents}
        hint={!sessions ? '' : sessions.length ? r.agentsHint(sessions.length, size(sessions.reduce((sum, s) => sum + s.memory, 0))) : r.agentsNone}
        sure={r.agentsSure}
        label={r.stop}
        off={sessions?.length === 0}
        run={ipc.stopSessions}
      />
      <Action name={r.wsl} hint={!state ? '' : state.wsl ? r.wslHint(size(state.wsl.host)) : r.wslNone} sure={r.wslSure} label={r.shutDown} off={!!state && !state.wsl} run={ipc.shutdownWsl} />
    </div>
  )
}

export function Relief() {
  const { open, later, now } = useCards()
  return (
    <div className="app" onMouseEnter={() => open && now(OPEN)} onMouseLeave={() => later('')} onKeyDown={(e) => e.key === 'Escape' && now('')}>
      <button type="button" className="tray-button hover" aria-label={t.relief.title} title={t.relief.title} aria-expanded={!!open} onClick={() => now(open ? '' : OPEN)}>
        <Icon name="gauge" />
      </button>
      {open && (
        <div className="popup relief-popup">
          <Actions />
        </div>
      )}
    </div>
  )
}
