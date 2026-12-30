import { convertFileSrc, invoke } from '@tauri-apps/api/core'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'

export type Appearance = 'system' | 'light' | 'dark'

export type ClockFont = 'Onest' | 'Literata' | 'Unbounded'

/** Для живої шпалери `file` є шляхом до project.json, для картинки шляхом або назвою вбудованої. */
export interface Wallpaper {
  kind: 'live' | 'picture'
  file: string
}

/** Усе, що зберігає тема. */
export interface Look {
  appearance: Appearance
  blur: boolean
  /** `#rrggbb`. `null`: власний колір світлої або темної теми. */
  accent: string | null
  clockFont: ClockFont
  transparency: number
  radius: number
  wallpaper: Wallpaper | null
}

export interface Theme extends Look {
  name: string
}

export interface Library {
  installed: boolean
  running: boolean
  paused: boolean
  muted: boolean
  items: { file: string; title: string; kind: string }[]
  current: Wallpaper
  /** Картинка Windows до першої зміни із Sill. */
  original: string | null
}

export interface Settings extends Look {
  themes: Theme[]
  accentFollows: boolean
  /** Остання шпалера, яка не з набору Sill. */
  ownWallpaper: Wallpaper | null
  updates: boolean
  panels: boolean
  iconsOpen: boolean
  widgets: boolean
  monitor: boolean
  developer: boolean
  layout: Widget[] | null
  trayShown: string[]
  dockWide: boolean
  dockPins: string[] | null
  startGroups: Group[]
}

export type WidgetKind = 'clock' | 'music' | 'cpu' | 'memory' | 'battery' | 'developer'

export interface Widget {
  id: number
  kind: WidgetKind
  c: number
  r: number
  w: number
  h: number
  alpha: number
  radius: number
}

export interface DesktopItem {
  id: string
  name: string
  icon: string | null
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
  top: boolean
  desktop_hidden: boolean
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

/** Позначка сповіщень, яку програма поставила на свою іконку. `count`: число з її опису. */
export interface Badge {
  icon: string
  count: string | null
}

export interface TrayItem {
  id: string
  app: string
  tip: string
  icon: string
}

export interface System {
  language: { short: string; name: string } | null
  network: { name: string; wifi: boolean; bars: number; internet: boolean } | null
  volume: { level: number; muted: boolean } | null
  battery: { level: number; plugged: boolean; minutes: number | null } | null
  microphone: string[]
}

export interface Media {
  title: string
  artist: string
  cover: string | null
  playing: boolean
  previous: boolean
  next: boolean
  seek: boolean
  shuffle: boolean | null
  repeat: boolean | null
  duration: number
  position: number
  at: number
}

export type MediaAction = 'toggle' | 'next' | 'previous' | { seek: number } | { shuffle: boolean } | { repeat: boolean }

export interface Channel {
  name: string
  level: number
}

export type QuickToggle = 'wifi' | 'bluetooth' | 'focus'

export type Quick = Record<QuickToggle, boolean | null>

export interface Load {
  cpu: number | null
  memory: { used: number; total: number } | null
}

export type UsageOrder = 'cpu' | 'memory' | 'video'

/** Програма разом з усіма своїми процесами. `cpu`: відсоток від усіх ядер, `memory`: байти, для `video` відеопам'ять. */
export interface Usage {
  id: string
  name: string
  icon: string | null
  cpu: number
  memory: number
}

/** `others`: пам'ять програм поза списком. */
export interface TopUsage {
  apps: Usage[]
  others: number
  video: VideoMemory | null
}

/** Байти. `total`: обсяг самої відеокарти, а вбудована бере частину RAM і свого обсягу не має. */
export interface VideoMemory {
  used: number
  total: number | null
}

export type MonitorView = 'cpu' | 'memory' | 'overview'

/** Байти, `gpu` у відсотках. */
export interface SystemDetail {
  total: number
  available: number
  cached: number
  compressed: number | null
  committed: number
  commit_limit: number
  page_file: { used: number; total: number } | null
  gpu: number | null
  video: VideoMemory | null
}

export interface Wsl {
  /** Пам'ять комп'ютера, яку займає віртуальна машина. */
  host: number
  distros: string[]
  linux: { total: number; used: number; cache: number; free: number; available: number; swap_used: number; swap_total: number; cpu: number | null } | null
  config: { memory: string | null; swap: string | null; reclaim: string | null }
}

export type PartKind = 'agent' | 'mcp' | 'browser' | 'test' | 'other'

export interface SessionPart {
  kind: PartKind
  name: string
  count: number
  cpu: number | null
  memory: number
}

export interface Session {
  id: string
  /** Дистрибутив WSL. `null`: Windows. */
  place: string | null
  path: string
  started: number | null
  status: string | null
  cpu: number | null
  memory: number
  parts: SessionPart[]
}

export interface Developer {
  wsl: Wsl | null
  sessions: Session[]
}

export interface Worktree {
  path: string
  repo: string
  name: string
}

export interface Pane {
  x: number
  y: number
  width: number
  height: number
  radius: number
  margin: number
  blur: boolean
  opacity: number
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
export const wallpaperUrl = (file: string, size: number) => `${convertFileSrc('', 'wallpaper')}?${new URLSearchParams({ file, size: String(size) })}`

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
  /** За `AppWindow.id`. */
  badges: () => invoke<Record<number, Badge>>('badges'),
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
  openWindowsSettings: (page: 'display' | 'sound' | 'mixer' | 'network' | 'wifi' | 'bluetooth' | 'troubleshoot' | 'all') => invoke<void>('open_windows_settings', { page }),
  taskManager: () => invoke<void>('open_file', { path: 'taskmgr.exe' }),
  dashboard: (open: boolean) => invoke<void>('dashboard', { open }),
  media: () => invoke<Media | null>('media_state'),
  openPlayer: () => invoke<void>('open_player'),
  mediaAction: (action: MediaAction) => invoke<void>('media_action', { action }),
  update: () => invoke<{ version: string; ready: string | null }>('update_state'),
  installUpdate: () => invoke<void>('install_update'),
  autostart: () => invoke<boolean>('autostart_state'),
  setAutostart: (on: boolean) => invoke<void>('set_autostart', { on }),
  wallpapers: () => invoke<Library>('wallpapers'),
  setWallpaper: (wallpaper: Wallpaper) => invoke<void>('set_wallpaper', { wallpaper }),
  wallpaperColours: (file: string) => invoke<string[]>('wallpaper_colours', { file }),
  controlWallpaper: (control: 'open' | 'pause' | 'stop' | 'play' | 'mute' | 'unmute') => invoke<void>('control_wallpaper', { control }),
  pickPicture: () => invoke<string | null>('pick_picture'),
  /** Гучність програми, де грає музика. `null`, якщо її звук не знайдено. */
  playerVolume: () => invoke<Channel | null>('player_volume'),
  setPlayerVolume: (level: number) => invoke<void>('set_player_volume', { level }),
  setVolume: (level: number) => invoke<void>('set_volume', { level }),
  quick: () => invoke<Quick>('quick_state'),
  setQuick: (toggle: QuickToggle, on: boolean) => invoke<void>('set_quick', { toggle, on }),
  load: () => invoke<Load>('load'),
  showMonitor: (view: MonitorView) => invoke<void>('show_monitor', { view }),
  systemDetail: () => invoke<SystemDetail | null>('system_detail'),
  developer: () => invoke<Developer | null>('developer_state'),
  /** `null`: Wallpaper Engine не працює. */
  wallpaperStopped: () => invoke<boolean | null>('wallpaper_stopped'),
  stretchBar: (on: boolean) => invoke<void>('stretch_bar', { on }),
  stopSessions: () => invoke<void>('stop_sessions'),
  shutdownWsl: () => invoke<boolean>('shutdown_wsl'),
  worktrees: () => invoke<Worktree[]>('worktrees'),
  processes: (order: UsageOrder) => invoke<TopUsage>('processes', { order }),
  desktopItems: () => invoke<DesktopItem[]>('desktop_items'),
  desktopMenu: (ids: string[]) => invoke<void>('desktop_menu', { ids }),
  /** Файли до Кошика, «Цей ПК» і Кошик просто зникають зі столу. */
  deleteDesktopItems: (ids: string[]) => invoke<void>('delete_desktop_items', { ids }),
  showSystemIcons: (show: boolean) => invoke<void>('show_system_icons', { show }),
  /** Без цього вікно столу не отримує натискань клавіш. */
  focusDesktop: () => invoke<void>('focus_desktop'),
  editDesktop: (on: boolean) => invoke<void>('edit_desktop', { on }),
  power: (action: PowerAction) => invoke<void>('power', { action }),
}
