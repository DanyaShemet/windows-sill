import { useEffect, useRef, useState } from 'react'
import './controls.css'

/** Доки повзунок тягнуть, він показує своє значення, а не те, що запізно приходить із системи. */
export function Range({ label, value, max, text, disabled, onInput, onCommit }: {
  label: string
  value: number
  max: number
  text?: string
  disabled?: boolean
  onInput?: (value: number) => void
  onCommit?: (value: number) => void
}) {
  const [draft, setDraft] = useState<number | null>(null)
  const timer = useRef(0)
  useEffect(() => () => clearTimeout(timer.current), [])
  const shown = Math.min(draft ?? value, max)
  const commit = () => {
    if (draft === null) return
    onCommit?.(draft)
    clearTimeout(timer.current)
    timer.current = window.setTimeout(() => setDraft(null), 600)
  }
  return (
    <input
      type="range"
      className="range"
      aria-label={label}
      aria-valuetext={text}
      min={0}
      max={max}
      disabled={disabled}
      value={shown}
      style={{ backgroundSize: `${max ? (shown / max) * 100 : 0}% 6px, 100% 6px` }}
      onChange={(e) => {
        clearTimeout(timer.current)
        const next = Number(e.target.value)
        setDraft(next)
        onInput?.(next)
      }}
      onPointerUp={commit}
      onKeyUp={commit}
      onBlur={commit}
    />
  )
}
