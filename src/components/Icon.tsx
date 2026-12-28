import type { ReactNode } from 'react'

const ICONS = {
  home: <path d="M4 11l8-7 8 7v8.5H4zM10 19.5v-5h4v5" />,
  bar: (
    <>
      <rect x="3.5" y="5" width="17" height="14" rx="3" />
      <path d="M8 8.5h8" strokeWidth="2.6" />
    </>
  ),
  display: (
    <>
      <rect x="3" y="4.5" width="18" height="12" rx="2.5" />
      <path d="M8.5 20h7M12 16.5V20" />
    </>
  ),
  widgets: (
    <>
      <rect x="4" y="4" width="7" height="7" rx="2" />
      <rect x="13.5" y="4" width="6.5" height="16" rx="2" />
      <rect x="4" y="13.5" width="7" height="6.5" rx="2" />
    </>
  ),
  blur: <path d="M12 3.8c3.4 3.6 6 6.6 6 9.8a6 6 0 0 1-12 0c0-3.2 2.6-6.2 6-9.8zM12 16.6a3 3 0 0 1-3-3" />,
  theme: (
    <>
      <path d="M12 3.5a8.5 8.5 0 1 0 0 17c1.6 0 2-1 1.6-2.2-.5-1.5.4-2.8 2-2.8H18c1.6 0 2.5-1.2 2.5-3 0-5-3.8-9-8.5-9z" />
      <path d="M8 11h.01M11 7.5h.01M15.5 8.5h.01" strokeWidth="2.6" />
    </>
  ),
  undo: <path d="M8.5 5L4.5 9l4 4M5 9h9a5 5 0 0 1 0 10h-4" />,
  min: <path d="M6 12h12" />,
  max: <rect x="6" y="6" width="12" height="12" rx="2" />,
  close: <path d="M6 6l12 12M18 6L6 18" />,
  chevron: <path d="M14.5 6.5L9 12l5.5 5.5" />,
  mic: (
    <>
      <rect x="9" y="3.5" width="6" height="11" rx="3" fill="currentColor" />
      <path d="M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3" />
    </>
  ),
  wifi: <path d="M3.5 9.5c5-4.6 12-4.6 17 0M6.5 13c3.3-3 7.7-3 11 0M9.5 16.3c1.5-1.3 3.5-1.3 5 0M12 19.2h.01" />,
  wifiMedium: (
    <>
      <path d="M3.5 9.5c5-4.6 12-4.6 17 0" opacity="0.35" />
      <path d="M6.5 13c3.3-3 7.7-3 11 0M9.5 16.3c1.5-1.3 3.5-1.3 5 0M12 19.2h.01" />
    </>
  ),
  wifiWeak: (
    <>
      <path d="M3.5 9.5c5-4.6 12-4.6 17 0M6.5 13c3.3-3 7.7-3 11 0" opacity="0.35" />
      <path d="M9.5 16.3c1.5-1.3 3.5-1.3 5 0M12 19.2h.01" />
    </>
  ),
  ethernet: (
    <>
      <rect x="9" y="3.5" width="6" height="5" rx="1.5" />
      <rect x="3.5" y="15.5" width="6" height="5" rx="1.5" />
      <rect x="14.5" y="15.5" width="6" height="5" rx="1.5" />
      <path d="M12 8.5V12M6.5 15.5V12h11v3.5" />
    </>
  ),
  offline: (
    <>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M6 18L18 6" />
    </>
  ),
  sound: <path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9.5c1.3 1.4 1.3 3.6 0 5M18 7c2.7 2.8 2.7 7.2 0 10" />,
  soundLow: <path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9.5c1.3 1.4 1.3 3.6 0 5" />,
  muted: <path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM16 9.8l4.4 4.4M20.4 9.8L16 14.2" />,
  search: (
    <>
      <circle cx="11" cy="11" r="6.5" />
      <path d="M16 16l4.5 4.5" />
    </>
  ),
  settings: (
    <>
      <path d="M4 7h8.5M17.5 7H20M4 17h2.5M11.5 17H20" />
      <circle cx="15" cy="7" r="2.5" />
      <circle cx="9" cy="17" r="2.5" />
    </>
  ),
  lock: (
    <>
      <rect x="5" y="10.5" width="14" height="10" rx="2.5" />
      <path d="M8 10.5V8a4 4 0 0 1 8 0v2.5" />
    </>
  ),
  moon: <path d="M19.5 14.5A8 8 0 0 1 9.5 4.5a8 8 0 1 0 10 10z" />,
  restart: <path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3L20 9.5M20 4.5v5h-5" />,
  power: <path d="M12 3.5V12M7 6.5a8 8 0 1 0 10 0" />,
  dock: (
    <>
      <rect x="3.5" y="5" width="17" height="14" rx="3" />
      <path d="M8 15.5h8" strokeWidth="2.6" />
    </>
  ),
  desktop: (
    <>
      <rect x="3.5" y="5" width="17" height="14" rx="3" />
      <path d="M12 8.5v6M9.3 12l2.7 2.7 2.7-2.7" />
    </>
  ),
  music: (
    <>
      <path d="M9 17.5V6l10-2v11.5" />
      <circle cx="6.5" cy="17.5" r="2.5" />
      <circle cx="16.5" cy="15.5" r="2.5" />
    </>
  ),
  timer: (
    <>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 7v5l3 2" />
    </>
  ),
  bluetooth: <path d="M7 8l10 8-5 4.5v-17L17 8 7 16" />,
  play: <path d="M8 5.5v13l10.5-6.5z" fill="currentColor" />,
  pause: <path d="M8.5 6v12M15.5 6v12" strokeWidth="3.6" />,
  previous: (
    <>
      <path d="M18 6.5v11L9.5 12z" fill="currentColor" />
      <path d="M6 6.5v11" />
    </>
  ),
  next: (
    <>
      <path d="M6 6.5v11l8.5-5.5z" fill="currentColor" />
      <path d="M18 6.5v11" />
    </>
  ),
  shuffle: <path d="M3.5 7h3.2c4.5 0 5.6 10 10.1 10h3.4M3.5 17h3.2c1.8 0 3-1.5 4-3.3M13.3 9.5c.9-1.5 2-2.5 3.5-2.5h3.4M17.8 4.5L20.4 7l-2.6 2.5M17.8 14.5l2.6 2.5-2.6 2.5" />,
  repeat: <path d="M4.5 11V9.5a3 3 0 0 1 3-3h11M16 4l2.6 2.5L16 9M19.5 13v1.5a3 3 0 0 1-3 3h-11M8 20l-2.6-2.5L8 15" />,
  bin: <path d="M4.5 7h15M9.5 7V4.5h5V7M6.5 7l1 12.5h9l1-12.5M10.3 10.5v5.5M13.7 10.5v5.5" />,
  resize: <path d="M17.5 9v8.5H9" strokeWidth="2.4" />,
  battery: (
    <>
      <rect x="2.5" y="7.5" width="16.5" height="9" rx="2.5" />
      <path d="M21.5 10.8v2.4M6 10.5v3M9.5 10.5v3M13 10.5v3" />
    </>
  ),
  folder: <path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2.5h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z" />,
  island: (
    <>
      <rect x="3.5" y="5" width="17" height="14" rx="3" />
      <rect x="8" y="7.5" width="8" height="3.6" rx="1.8" fill="currentColor" />
    </>
  ),
  start: (
    <g fill="currentColor" stroke="none">
      <rect x="3" y="3" width="8.4" height="8.4" rx="1.6" />
      <rect x="12.6" y="3" width="8.4" height="8.4" rx="1.6" />
      <rect x="3" y="12.6" width="8.4" height="8.4" rx="1.6" />
      <rect x="12.6" y="12.6" width="8.4" height="8.4" rx="1.6" />
    </g>
  ),
} satisfies Record<string, ReactNode>

export type IconName = keyof typeof ICONS

export function Icon({ name, size = 20 }: { name: IconName; size?: number }) {
  return (
    <svg className="icon" viewBox="0 0 24 24" style={{ width: size, height: size }} aria-hidden="true">
      {ICONS[name]}
    </svg>
  )
}
