import { useEffect } from 'react'
import { ipc, type Pane } from './ipc'

const SETTLED_FRAMES = 6
const PANES = '.glass, .surface, .dock-edge, .bare'

function measure(): Pane[] {
  return [...document.querySelectorAll<HTMLElement>(PANES)].map((el) => {
    const r = el.getBoundingClientRect()
    const style = getComputedStyle(el)
    return {
      x: r.x,
      y: r.y,
      width: r.width,
      height: r.height,
      radius: parseFloat(style.borderTopLeftRadius) || 0,
      margin: Number(el.dataset.margin ?? 0),
      blur: el.classList.contains('glass'),
      opacity: Number(style.opacity),
    }
  })
}

/**
 * Передає Windows положення панелей: `.glass` отримує системне розмиття, `.surface` непрозора.
 * У вікні смуги все поза ними обрізане разом із кліками, `data-margin` лишає місце для тіні.
 * Після кожної зміни стежить покадрово, доки анімація не завершиться.
 */
export function useGlass(blur: boolean) {
  useEffect(() => {
    let frame = 0
    let still = 0
    let last = ''
    let sending = false
    const tick = () => {
      const panes = measure()
      const key = JSON.stringify([panes, devicePixelRatio])
      if (key === last) still += 1
      else if (!sending) {
        // Чекаємо на відповідь: паралельні виклики могли б прийти в іншому порядку.
        still = 0
        last = key
        sending = true
        void ipc.setPanes(panes, blur).finally(() => (sending = false))
      }
      frame = still < SETTLED_FRAMES ? requestAnimationFrame(tick) : 0
    }
    const wake = () => {
      still = 0
      if (!frame) frame = requestAnimationFrame(tick)
    }
    const resize = new ResizeObserver(wake)
    const watch = () => {
      resize.disconnect()
      document.querySelectorAll(PANES).forEach((el) => resize.observe(el))
      wake()
    }
    const changes = new MutationObserver(watch)
    changes.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['class', 'data-solid', 'data-hidden', 'data-open', 'data-view', 'data-at'] })
    addEventListener('resize', wake)
    watch()
    return () => {
      cancelAnimationFrame(frame)
      resize.disconnect()
      changes.disconnect()
      removeEventListener('resize', wake)
    }
  }, [blur])
}
