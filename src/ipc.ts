import { convertFileSrc, invoke } from '@tauri-apps/api/core'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'

export type Appearance = 'system' | 'light' | 'dark'

export interface Settings {
  bar: boolean
  hideTaskbar: boolean
  appearance: Appearance
  blur: boolean
  trayShown: string[]
  dock: boolean
  dockWide: boolean
  start: boolean
  dockPins: string[] | null
  startGroups: Group[]
}

export interface Group {
  name: string
  apps: string[]
}

export interface Entry {
  id: string
  name: string
  icon: string | null
  target: string
}

export interface RecentFile {
  path: string
  name: string
  icon: string | null
  used: number
}

export interface Catalog {
  apps: Entry[]
  recent: RecentFile[]
  user: string
}

export interface DockState {
  covered: boolean
  fullscreen: boolean
}

export type PowerAction = 'lock' | 'sleep' | 'restart' | 'shutdown'

export interface BarState {
  primary: boolean
  solid: boolean
  fullscreen: boolean
}

export interface AppWindow {
  id: number
  title: string
  minimized: boolean
}

export interface App {
  id: string
  name: string
  icon: string | null
  windows: AppWindow[]
  active: number | null
  recent: number
}

export interface TrayItem {
  id: string
  app: string
  tip: string
  icon: string
  attention: boolean
}

export interface System {
  language: { short: string; name: string } | null
  network: { name: string; wifi: boolean; bars: number; internet: boolean } | null
  volume: { level: number; muted: boolean } | null
  battery: { level: number; plugged: boolean } | null
  microphone: string[]
}

export interface Pane {
  x: number
  y: number
  width: number
  height: number
  radius: number
  margin: number
  blur: boolean
}

export interface Slot {
  id: number
  x: number
  y: number
  width: number
  height: number
}

export type Press = 'left' | 'double' | 'right'

export const currentWindow = getCurrentWebviewWindow()

export const iconUrl = (id: string) => convertFileSrc(id, 'icon')

export const ipc = {
  getSettings: () => invoke<Settings>('get_settings'),
  setSettings: (settings: Settings) => invoke<void>('set_settings', { settings }),
  barState: () => invoke<BarState>('bar_state'),
  setPanes: (panes: Pane[], blur: boolean) => invoke<void>('set_panes', { panes, blur }),
  showSettings: () => invoke<void>('show_settings'),
  restoreWindows: () => invoke<void>('restore_windows'),
  apps: () => invoke<App[]>('apps'),
  activateWindow: (id: number) => invoke<void>('activate_window', { id }),
  minimizeWindow: (id: number) => invoke<void>('minimize_window', { id }),
  closeWindow: (id: number) => invoke<void>('close_window', { id }),
  setThumbnails: (slots: Slot[]) => invoke<void>('set_thumbnails', { slots }),
  trayItems: () => invoke<TrayItem[]>('tray_items'),
  pressTray: (id: string, press: Press) => invoke<void>('press_tray', { id, press }),
  system: () => invoke<System>('system_state'),
  nextLanguage: () => invoke<void>('next_language'),
  toggleDesktop: () => invoke<void>('toggle_desktop'),
  leaveBar: () => invoke<void>('leave_bar'),
  dockState: () => invoke<DockState>('dock_state'),
  allApps: () => invoke<App[]>('all_apps'),
  catalog: () => invoke<Catalog>('catalog'),
  startMenu: (open: boolean) => invoke<void>('start_menu', { open }),
  launchApp: (id: string) => invoke<void>('launch_app', { id }),
  openFile: (path: string) => invoke<void>('open_file', { path }),
  openWindowsSettings: (page: 'display' | 'sound' | 'all') => invoke<void>('open_windows_settings', { page }),
  power: (action: PowerAction) => invoke<void>('power', { action }),
}
