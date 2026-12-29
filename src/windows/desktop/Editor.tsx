import { type CSSProperties, type PointerEvent, useEffect, useState } from 'react'
import { Icon, type IconName } from '../../components/Icon'
import { Range } from '../../components/Range'
import { Segmented } from '../../components/Segmented'
import { ipc, type Look, type Widget, type WidgetKind } from '../../ipc'
import { t } from '../../strings'
import { create, type Grid, inside, LEFT, near, rectOf, settle, SIZES, STEP, TOP } from '../layout'
import { WidgetBody, type WidgetData } from './WidgetBody'

const UNDO = 20
const PANEL = { width: 300, height: 300, gap: 18 }
const ICONS: Record<WidgetKind, IconName> = { clock: 'timer', music: 'music', cpu: 'display', memory: 'widgets', battery: 'battery', developer: 'gauge' }
const ARROWS: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }

export const frame = (w: Widget): CSSProperties => {
  const { x, y, width, height } = rectOf(w)
  return { left: x, top: y, width, height, '--glass': `color-mix(in srgb, var(--solid) ${100 - w.alpha}%, transparent)`, '--radius-widget': `${w.radius}px` } as CSSProperties
}

interface Drag {
  id: number
  size: boolean
  from: { x: number; y: number }
  dx: number
  dy: number
}

export function Editor({ look, kinds, list, grid, data, onSave }: { look: Look; kinds: WidgetKind[]; list: Widget[]; grid: Grid; data: WidgetData; onSave: (list: Widget[]) => void }) {
  const [history, setHistory] = useState<Widget[][]>([])
  const [selected, setSelected] = useState<number | null>(null)
  const [drag, setDrag] = useState<Drag | null>(null)
  /** Повзунок тягнуть: показуємо одразу, зберігаємо, коли відпустять. */
  const [draft, setDraft] = useState<Partial<Widget>>({})
  const [noRoom, setNoRoom] = useState(false)
  const d = t.desktop
  const chosen = list.find((w) => w.id === selected)

  const save = (next: Widget[] | null) => {
    setNoRoom(!next)
    if (!next) return
    setHistory([...history, list].slice(-UNDO))
    onSave(next)
  }
  const undo = () => {
    const last = history.at(-1)
    if (!last) return
    setHistory(history.slice(0, -1))
    setNoRoom(false)
    onSave(last)
  }
  const replace = (next: Widget) => save(settle(list.map((w) => (w.id === next.id ? next : w)), next.id, grid))
  const remove = (id: number) => {
    save(list.filter((w) => w.id !== id))
    setSelected(null)
  }
  const add = (kind: WidgetKind) => {
    const id = Math.max(0, ...list.map((w) => w.id)) + 1
    const middle = create(id, kind, kind === 'battery' ? 0 : 1, Math.floor(grid.cols / 2) - 2, Math.floor(grid.rows / 2) - 1, look)
    const at = near(middle, list, grid)
    save(at && [...list, at])
    if (at) setSelected(id)
  }

  /** Куди стане віджет, якщо його зараз відпустити. */
  const target = (w: Widget, by: Drag): Widget => {
    if (!by.size) return inside({ ...w, c: Math.round(w.c + by.dx / STEP), r: Math.round(w.r + by.dy / STEP) }, grid)
    const { width, height } = rectOf(w)
    const off = ([sw, sh]: [number, number]) => {
      const r = rectOf({ ...w, w: sw, h: sh })
      return Math.abs(r.width - width - by.dx) + Math.abs(r.height - height - by.dy)
    }
    const sizes = SIZES[w.kind].filter(([sw, sh]) => w.c + sw <= grid.cols && w.r + sh <= grid.rows)
    const best = sizes.reduce<[number, number]>((a, b) => (off(b) < off(a) ? b : a), [w.w, w.h])
    return { ...w, w: best[0], h: best[1] }
  }
  const grab = (e: PointerEvent, id: number, size: boolean) => {
    if (e.button !== 0) return
    e.currentTarget.setPointerCapture(e.pointerId)
    setSelected(id)
    setDrag({ id, size, from: { x: e.clientX, y: e.clientY }, dx: 0, dy: 0 })
  }
  const pull = (e: PointerEvent) => drag && setDrag({ ...drag, dx: e.clientX - drag.from.x, dy: e.clientY - drag.from.y })
  const drop = (e: PointerEvent) => {
    const w = drag && list.find((x) => x.id === drag.id)
    setDrag(null)
    if (!w || e.type === 'pointercancel') return
    const next = target(w, drag)
    if (next.c !== w.c || next.r !== w.r || next.w !== w.w || next.h !== w.h) replace(next)
  }

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        if (selected === null) void ipc.editDesktop(false)
        else setSelected(null)
      } else if (e.ctrlKey && e.code === 'KeyZ') undo()
      else if (chosen && (e.target as HTMLElement).tagName !== 'INPUT') {
        const move = ARROWS[e.key]
        if (move) {
          e.preventDefault()
          replace(inside({ ...chosen, c: chosen.c + move[0], r: chosen.r + move[1] }, grid))
        } else if (e.key === 'Delete') remove(chosen.id)
      }
    }
    addEventListener('keydown', key)
    return () => removeEventListener('keydown', key)
  })

  const lead = drag && list.find((w) => w.id === drag.id)
  const ghost = lead && target(lead, drag)
  /** Сусіди розступаються ще до того, як віджет відпустять. */
  const shown = (ghost && settle(list.map((w) => (w.id === ghost.id ? ghost : w)), ghost.id, grid)) || list
  const beside = (w: Widget): CSSProperties => {
    const { x, y, width } = rectOf(w)
    const right = x + width + PANEL.gap
    return {
      left: right + PANEL.width + LEFT < innerWidth ? right : Math.max(LEFT, x - PANEL.width - PANEL.gap),
      top: Math.min(y, innerHeight - PANEL.height - 96),
    }
  }
  const slider = (key: 'alpha' | 'radius', name: string, max: number, unit: string) => {
    const value = draft[key] ?? chosen![key]
    return (
      <div>
        <div className="editor-value">
          <span>{name}</span>
          <span className="num">{value}{unit}</span>
        </div>
        <Range
          key={`${chosen!.id}-${key}`}
          label={name}
          value={value}
          max={max}
          onInput={(v) => setDraft({ [key]: v })}
          onCommit={(v) => {
            setDraft({})
            save(list.map((w) => (w.id === chosen!.id ? { ...w, [key]: v } : w)))
          }}
        />
      </div>
    )
  }

  return (
    <div className="editor" aria-label={d.edit}>
      <div className="editor-back glass" onPointerDown={() => setSelected(null)} />
      <svg className="editor-grid" aria-hidden="true">
        <defs>
          <pattern id="cells" x={LEFT} y={TOP} width={STEP} height={STEP} patternUnits="userSpaceOnUse">
            <rect x="0.5" y="0.5" width="71" height="71" rx="16" fill="rgba(255,255,255,.035)" stroke="rgba(255,255,255,.17)" />
          </pattern>
        </defs>
        <rect x={LEFT} y={TOP} width={grid.cols * STEP - 16} height={grid.rows * STEP - 16} fill="url(#cells)" />
      </svg>
      {ghost && <div className="editor-ghost" style={frame(ghost)} />}
      {list.map((saved, i) => {
        const mine = drag?.id === saved.id ? drag : null
        const moving = mine && !mine.size
        const w = { ...(moving ? saved : shown[i]!), ...(saved.id === selected ? draft : {}) }
        return (
          <div
            key={w.id}
            className="widget editor-widget"
            data-at={moving ? `${mine.dx},${mine.dy}` : ''}
            data-selected={w.id === selected}
            data-moving={!!mine}
            style={{ ...frame(w), ...(moving && { transform: `translate(${mine.dx}px, ${mine.dy}px)` }) }}
          >
            <div className="editor-body" inert>
              <WidgetBody widget={w} data={data} />
            </div>
            <button
              type="button"
              className="editor-grab"
              aria-label={d.move(d.kinds[w.kind])}
              onPointerDown={(e) => grab(e, w.id, false)}
              onPointerMove={pull}
              onPointerUp={drop}
              onPointerCancel={drop}
              onFocus={() => setSelected(w.id)}
            />
            {w.id === selected && (
              <span className="editor-resize" title={d.resize} onPointerDown={(e) => grab(e, w.id, true)} onPointerMove={pull} onPointerUp={drop} onPointerCancel={drop}>
                <span>
                  <Icon name="resize" size={18} />
                </span>
              </span>
            )}
          </div>
        )
      })}
      {chosen && !drag && (
        <aside className="surface editor-panel" data-theme="dark" style={beside(chosen)} aria-label={d.settings}>
          <div className="editor-title">
            <h2>{d.kinds[chosen.kind]}</h2>
            <button type="button" className="hover" aria-label={d.closeSettings} title={d.closeSettings} onClick={() => setSelected(null)}>
              <Icon name="close" />
            </button>
          </div>
          <Segmented
            label={d.settings}
            value={String(SIZES[chosen.kind].findIndex(([w, h]) => w === chosen.w && h === chosen.h))}
            options={d.sizes.map((label, i) => ({ value: String(i), label }))}
            onChange={(i) => {
              const [w, h] = SIZES[chosen.kind][Number(i)]!
              if (w <= grid.cols && h <= grid.rows) replace(inside({ ...chosen, w, h }, grid))
              else setNoRoom(true)
            }}
          />
          {chosen.kind !== 'clock' && (
            <>
              {slider('alpha', d.transparency, 90, '%')}
              {slider('radius', d.radius, 40, ' px')}
            </>
          )}
          <button type="button" className="editor-remove hover" onClick={() => remove(chosen.id)}>
            <Icon name="bin" />
            {d.remove}
          </button>
        </aside>
      )}
      <nav className="surface editor-bar" data-theme="dark" aria-label={d.edit}>
        <span className="editor-add">{d.add}</span>
        {kinds.map((kind) => (
          <button key={kind} type="button" className="hover" onClick={() => add(kind)}>
            <Icon name={ICONS[kind]} />
            {d.kinds[kind]}
          </button>
        ))}
        <span className="editor-note" role="status">{noRoom && d.noRoom}</span>
        <button type="button" className="hover" disabled={!history.length} onClick={undo}>
          <Icon name="undo" />
          {d.undo}
        </button>
        <button type="button" className="editor-done" onClick={() => void ipc.editDesktop(false)}>
          {d.done}
        </button>
      </nav>
    </div>
  )
}
