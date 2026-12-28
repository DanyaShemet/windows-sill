import { type RefObject, useLayoutEffect } from 'react'

const EDGE = 12

/** Зсуває картку, якщо вона виходить за правий або лівий край екрана. */
export function usePopupShift(box: RefObject<HTMLElement | null>) {
  useLayoutEffect(() => {
    const el = box.current!
    el.style.transform = ''
    const { left, right } = el.getBoundingClientRect()
    const by = Math.max(Math.min(0, innerWidth - EDGE - right), EDGE - left)
    if (left < EDGE || by < 0) el.style.transform = `translateX(${by}px)`
  })
}
