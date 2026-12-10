export type UiStyleId =
  | 'system'
  | 'apple'
  | 'agentql'
  | 'authkit'
  | 'factory'
  | 'discord'
  | 'graphite'
  | 'fey'
  | 'monad'
  | 'ui'
  | 'gta6'
  | 'mhwild'
  | 'pokemon'
  | 'dmc'
  | 'ff7r'

export interface UiStylePalette {
  bg: string
  line: string
  accent: string
  gs: string
  ge: string
}

export interface UiStyleOption {
  id: UiStyleId
  label: string
  palette: UiStylePalette
}

export const UI_STYLE_OPTIONS: ReadonlyArray<UiStyleOption> = [
  { id: 'system', label: '系統預設', palette: { bg: '#0b0e12', line: '#2d3744', accent: '#f1f5f9', gs: '#202833', ge: '#0b0e12' } },
  { id: 'apple', label: 'Apple', palette: { bg: '#000000', line: '#333336', accent: '#f5f5f7', gs: '#1d1d1f', ge: '#000000' } },
  { id: 'agentql', label: 'AgentQL', palette: { bg: '#0b0c0e', line: '#172540', accent: '#ffffff', gs: '#0e111b', ge: '#0d172b' } },
  { id: 'authkit', label: 'AuthKit', palette: { bg: '#05060f', line: '#3f4959', accent: '#d1e4fa', gs: '#05060f', ge: '#141824' } },
  { id: 'factory', label: 'Factory', palette: { bg: '#101010', line: '#3d3a39', accent: '#eeeeee', gs: '#101010', ge: '#1d1a18' } },
  { id: 'discord', label: 'Discord', palette: { bg: '#1e2126', line: '#50555f', accent: '#ffffff', gs: '#23272a', ge: '#2c2f33' } },
  { id: 'graphite', label: 'Graphite', palette: { bg: '#0a0a0a', line: '#262626', accent: '#fafafa', gs: '#171717', ge: '#0a0a0a' } },
  { id: 'fey', label: 'Fey', palette: { bg: '#0b0b0b', line: '#525252', accent: '#ffffff', gs: '#191919', ge: '#0b0b0b' } },
  { id: 'monad', label: 'Monad', palette: { bg: '#f6f3f1', line: '#cecac8', accent: '#000000', gs: '#f6f3f1', ge: '#ede9e5' } },
  { id: 'ui', label: 'Ui', palette: { bg: '#f5f5f5', line: '#e5e5e5', accent: '#0a0a0a', gs: '#ffffff', ge: '#f5f5f5' } },
  { id: 'gta6', label: 'GTA 6', palette: { bg: '#10081c', line: '#ff3d9a', accent: '#fff0f7', gs: '#1b0d30', ge: '#090b1a' } },
  { id: 'mhwild', label: 'Monster Hunter Wild', palette: { bg: '#13100d', line: '#d98a2b', accent: '#f7ebd8', gs: '#1f1812', ge: '#0e0c0a' } },
  { id: 'pokemon', label: 'Pokemon', palette: { bg: '#0d1526', line: '#ef4444', accent: '#f8fafc', gs: '#17233d', ge: '#0a101d' } },
  { id: 'dmc', label: 'Devil May Cry', palette: { bg: '#0a070b', line: '#dc2626', accent: '#f3f4f6', gs: '#1b0b12', ge: '#070609' } },
  { id: 'ff7r', label: 'Final Fantasy 7 Rebirth', palette: { bg: '#071419', line: '#14b8a6', accent: '#e6fffa', gs: '#0b2229', ge: '#061015' } },
]

export function normalizeUiStyle(raw: unknown): UiStyleId {
  const s = typeof raw === 'string' ? raw.trim().toLowerCase() : ''
  const match = UI_STYLE_OPTIONS.find((o) => o.id === s)
  return match ? match.id : 'system'
}

export function uiStylePalette(id: UiStyleId): UiStylePalette {
  return (UI_STYLE_OPTIONS.find((o) => o.id === id) || UI_STYLE_OPTIONS[0]).palette
}
