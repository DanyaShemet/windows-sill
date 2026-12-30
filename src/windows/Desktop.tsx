import { Component, type ReactNode, useEffect, useState } from 'react'
import { ipc, type MonitorView, type Settings, type WidgetKind } from '../ipc'
import { t } from '../strings'
import { useBackendValue } from '../useBackendValue'
import { useGlass } from '../useGlass'
import { usePolled } from '../usePolled'
import './Desktop.css'
import { Editor, frame } from './desktop/Editor'
import { IconPanel } from './desktop/IconPanel'
import { WidgetBody } from './desktop/WidgetBody'
import { fit, gridOf, initial, KINDS } from './layout'
import { useLoad } from './useLoad'

const closed = async () => false
/** Заради кількості агентів Sill щоразу заходить у WSL, тому нечасто. */
const AGENTS_EVERY = 30_000
const VIEWS: Partial<Record<WidgetKind, MonitorView>> = { cpu: 'cpu', memory: 'memory', developer: 'overview' }

/** Збій віджетів не забирає панель іконок, і навпаки. */
class Module extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false }
  static getDerivedStateFromError = () => ({ failed: true })
  render() {
    return this.state.failed ? null : this.props.children
  }
}

function useGrid() {
  const [grid, setGrid] = useState(() => gridOf(innerWidth, innerHeight))
  useEffect(() => {
    const read = () => setGrid(gridOf(innerWidth, innerHeight))
    addEventListener('resize', read)
    return () => removeEventListener('resize', read)
  }, [])
  return grid
}

function Widgets({ settings, editing, active }: { settings: Settings; editing: boolean; active: boolean }) {
  const grid = useGrid()
  const system = useBackendValue(ipc.system, 'system')
  const media = useBackendValue(ipc.media, 'media')
  // Доки невідомо, чи є батарея, початкову розкладку не скласти.
  const list = settings.layout ?? (system && initial(grid, !!system.battery, settings))
  const has = (...kinds: WidgetKind[]) => active && !!list?.some((w) => kinds.includes(w.kind))
  const developer = has('developer') && settings.developer
  const load = useLoad(has('cpu', 'memory') || developer)
  const agents = usePolled(ipc.developer, AGENTS_EVERY, developer)
  if (!list) return null
  const kinds = KINDS.filter((k) => k !== 'developer' || settings.developer)
  const shown = fit(list.filter((w) => kinds.includes(w.kind)), grid)
  const data = { media, battery: system?.battery ?? null, load, agents, active }
  if (editing) return <Editor look={settings} kinds={kinds} list={shown} grid={grid} data={data} onSave={(layout) => void ipc.setSettings({ ...settings, layout })} />
  return shown.map((w) => {
    const view = settings.monitor ? VIEWS[w.kind] : undefined
    return (
      <div key={w.id} className="widget" data-usage={!!view} style={frame(w)} title={view && t.monitor.open} onClick={view && (() => void ipc.showMonitor(view))} onContextMenu={() => void ipc.editDesktop(true)}>
        <WidgetBody widget={w} data={data} />
      </div>
    )
  })
}

export function Desktop({ settings }: { settings: Settings }) {
  const hidden = useBackendValue(ipc.dockState, 'dock-state')?.desktop_hidden ?? false
  const editing = (useBackendValue(closed, 'desktop-edit') ?? false) && settings.widgets
  const items = useBackendValue(ipc.desktopItems, 'desktop-items') ?? []
  useGlass(settings.blur)
  return (
    <main onContextMenu={(e) => e.preventDefault()}>
      {settings.widgets && (
        <Module>
          <Widgets settings={settings} editing={editing} active={editing || !hidden} />
        </Module>
      )}
      {settings.panels && !editing && items.length > 0 && (
        <Module>
          <IconPanel items={items} settings={settings} />
        </Module>
      )}
    </main>
  )
}
