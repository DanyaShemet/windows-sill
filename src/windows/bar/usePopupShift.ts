import { type RefObject, useLayoutEffect } from 'react'

const EDGE = 12

/** Зсуває картку вліво, якщо вона не вміщається до правого краю екрана. */
export function usePopupShift(box: RefObject<HTMLElement | null>) {
  useLayoutEffect(() => {
    const el = box.current!
    el.style.marginLeft = '0'
    const over = el.getBoundingClientRect().right + EDGE - innerWidth
    if (over > 0) el.style.marginLeft = `${-over}px`
  })
}
