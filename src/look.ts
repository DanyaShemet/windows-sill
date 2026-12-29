import type { CSSProperties } from 'react'
import type { ClockFont, Library, Look, Settings, Theme, Wallpaper } from './ipc'

/** Насичені для світлої теми й світлі для темної: відтінок беремо звідси, а яскравість під тему підбирає tokens.css. */
export const ACCENTS = ['#47632F', '#24564F', '#2C5670', '#6D4E7A', '#94452F', '#3A3D3C']

export const CLOCK_FONTS: ClockFont[] = ['Onest', 'Literata', 'Unbounded']

export const PICTURES = ['day.jpg', 'night.jpg', 'harbour.jpg', 'kelp.jpg', 'chalk.jpg']

export const DEFAULT_LOOK: Look = { appearance: 'system', blur: true, accent: null, clockFont: 'Onest', transparency: 34, radius: 26, wallpaper: null }

const preset = (name: string, look: Partial<Look>, file: string): Theme => ({ ...DEFAULT_LOOK, ...look, wallpaper: { kind: 'picture', file }, name })

export const PRESETS: Theme[] = [
  preset('Heath', { appearance: 'light', accent: '#47632F' }, 'day.jpg'),
  preset('Heath at night', { appearance: 'dark', accent: '#E8D48E', transparency: 38 }, 'night.jpg'),
  preset('Harbour', { appearance: 'light', accent: '#2C5670', clockFont: 'Literata', transparency: 28, radius: 14 }, 'harbour.jpg'),
  preset('Kelp', { appearance: 'dark', accent: '#C9DDB8', clockFont: 'Unbounded', transparency: 46, radius: 34 }, 'kelp.jpg'),
  preset('Chalk', { appearance: 'light', accent: '#3A3D3C', transparency: 20, radius: 8 }, 'chalk.jpg'),
]

export const lookOf = ({ appearance, blur, accent, clockFont, transparency, radius, wallpaper }: Look): Look => ({
  appearance, blur, accent, clockFont, transparency, radius, wallpaper,
})

export const same = (a: Wallpaper | null, b: Wallpaper | null) => !!a && !!b && a.kind === b.kind && a.file.toLowerCase() === b.file.toLowerCase()

export function sameLook(a: Look, b: Look): boolean {
  return same(a.wallpaper, b.wallpaper) && JSON.stringify(lookOf({ ...a, wallpaper: null })) === JSON.stringify(lookOf({ ...b, wallpaper: null }))
}

export const isOwn = ({ file }: Wallpaper) => file !== '' && !PICTURES.includes(file)

/** Шпалера людини, а не з набору Sill: теперішня або та, що була до пресета. Живу без Wallpaper Engine не показати. */
export function ownWallpaper({ current, original, running }: Pick<Library, 'current' | 'original' | 'running'>, saved: Wallpaper | null): Wallpaper | null {
  if (isOwn(current)) return current
  if (saved && (saved.kind === 'picture' || running)) return saved
  return original ? { kind: 'picture', file: original } : null
}

/** Прозорість і заокруглення теми отримують усі віджети, навіть налаштовані окремо. */
export function withLook(settings: Settings, patch: Partial<Look>): Settings {
  const next = { ...settings, ...patch }
  if (settings.layout && (next.transparency !== settings.transparency || next.radius !== settings.radius)) {
    next.layout = settings.layout.map((w) => ({
      ...w,
      alpha: next.transparency === settings.transparency ? w.alpha : next.transparency,
      radius: next.radius === settings.radius ? w.radius : next.radius,
    }))
  }
  return next
}

/** Своя тема з такою самою назвою оновлюється. */
export function saveTheme(themes: Theme[], name: string, look: Look): Theme[] {
  const theme = { name, ...lookOf(look) }
  return themes.some((x) => x.name === name) ? themes.map((x) => (x.name === name ? theme : x)) : [...themes, theme]
}

export const isDark = ({ appearance }: Look) => (appearance === 'system' ? matchMedia('(prefers-color-scheme: dark)').matches : appearance === 'dark')

export const lookStyle = (look: Look) =>
  ({
    // `initial` повертає власний акцент теми, навіть якщо довкола заданий інший.
    '--seed': look.accent ?? 'initial',
    '--opacity': `${100 - look.transparency}%`,
    '--clock-font': `'${look.clockFont} Variable'`,
  }) as CSSProperties
