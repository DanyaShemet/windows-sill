import { useEffect, useState } from 'react'
import { ipc } from '../ipc'
import './useLoad.css'

const EVERY = 2000
/** 30 вимірювань по 2 секунди: остання хвилина. */
const KEEP = 30

/** Процесор і пам'ять. Вимірюються лише поки `on`. */
export function useLoad(on: boolean) {
  const [cpu, setCpu] = useState<number[]>([])
  const [memory, setMemory] = useState<{ used: number; total: number; share: number } | null>(null)
  useEffect(() => {
    if (!on) return
    let live = true
    let timer = 0
    const read = async () => {
      const load = await ipc.load()
      if (!live) return
      if (load.cpu !== null) setCpu((old) => [...old, load.cpu!].slice(-KEEP))
      if (load.memory) setMemory({ ...load.memory, share: Math.round((load.memory.used / load.memory.total) * 100) })
      timer = window.setTimeout(read, EVERY)
    }
    // Після перерви старі стовпчики вже не «остання хвилина».
    setCpu([])
    void read()
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [on])
  return { cpu, memory }
}

export const size = (bytes: number) => {
  const mb = bytes / 1024 ** 2
  return mb < 1000 ? `${Math.round(mb)} MB` : `${(mb / 1024).toFixed(1)} GB`
}

export const percent = (value: number | undefined) => (value === undefined ? '–' : `${value}%`)

export function Reeds({ values, count }: { values: number[]; count: number }) {
  return (
    <div className="reeds" aria-hidden="true">
      {Array.from({ length: count }, (_, i) => (
        <span key={i}>
          <i style={{ height: `${values[values.length - count + i] ?? 0}%` }} />
        </span>
      ))}
    </div>
  )
}
