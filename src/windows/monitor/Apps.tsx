import { Segmented } from '../../components/Segmented'
import { ipc, type UsageOrder } from '../../ipc'
import { t } from '../../strings'
import { usePolled } from '../../usePolled'
import { AppIcon } from '../bar/Apps'
import { percent, Reeds, size, type useLoad } from '../useLoad'
import { Fact } from './Developer'

const EVERY = 2000
const SAMPLES = 30
// Сталі функції: нова на кожен кадр починала б опитування спочатку.
const LOAD = { cpu: () => ipc.processes('cpu'), memory: () => ipc.processes('memory') }

export function Apps({ order, onOrder, load, on }: { order: UsageOrder; onOrder: (order: UsageOrder) => void; load: ReturnType<typeof useLoad>; on: boolean }) {
  const top = usePolled(LOAD[order], EVERY, on)
  const apps = top?.apps
  const { cpu, memory } = load
  const m = t.monitor
  const byCpu = order === 'cpu'
  const most = Math.max(...(apps ?? []).map((a) => a[order]), Number.MIN_VALUE)
  const listed = (apps ?? []).reduce((sum, a) => sum + a.memory, top?.others ?? 0)
  const gb = (bytes: number, digits: number) => (bytes / 1024 ** 3).toFixed(digits)
  return (
    <>
      <Segmented
        label={m.title}
        value={order}
        options={[
          { value: 'cpu', label: t.dashboard.cpu },
          { value: 'memory', label: t.dashboard.memory },
        ]}
        onChange={onOrder}
      />
      <div className="monitor-total">
        <span className="monitor-value num">{percent(byCpu ? cpu.at(-1) : memory?.share)}</span>
        <span className="monitor-note num">{byCpu ? m.lastMinute : memory && t.desktop.memory(gb(memory.used, 1), gb(memory.total, 0))}</span>
        {byCpu ? (
          <Reeds values={cpu} count={SAMPLES} />
        ) : (
          <div className="monitor-memory" aria-hidden="true">
            <i style={{ width: `${memory?.share ?? 0}%` }} />
          </div>
        )}
      </div>
      {apps?.length === 0 && <p className="monitor-note">{m.none}</p>}
      <ol className="monitor-apps">
        {apps?.map((a) => (
          <li key={a.id}>
            <i className="monitor-share" style={{ width: `${(a[order] / most) * 100}%` }} aria-hidden="true" />
            <span className="monitor-icon">
              <AppIcon app={a} size={24} />
            </span>
            <span className="monitor-name" title={a.name}>{m.system[a.id] ?? a.name}</span>
            <span className="num">{byCpu ? `${a.cpu.toFixed(1)}%` : size(a.memory)}</span>
          </li>
        ))}
      </ol>
      {!byCpu && top && memory && listed > 0 && (
        <div>
          <Fact name={m.others}>{size(top.others)}</Fact>
          <Fact name={m.shared} hint={m.sharedHint}>{size(Math.max(0, memory.used - listed))}</Fact>
        </div>
      )}
    </>
  )
}
