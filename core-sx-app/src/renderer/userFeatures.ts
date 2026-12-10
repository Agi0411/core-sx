// New UI features: saved custom themes, personal FX presets, FX parameter copy / paste,
// UI-sound on/off, and "double-click a slider to reset it". Pure logic + localStorage helpers (unit-tested).
import { FX_DEFS, withDefaults } from './fx'
import type { FxType } from './fx'

type Store = Pick<Storage, 'getItem' | 'setItem'>
function defaultStore(): Store | null { try { return typeof localStorage !== 'undefined' ? localStorage : null } catch { return null } }
function readJson<T>(key: string, fallback: T, store: Store | null = defaultStore()): T {
  try { const raw = store?.getItem(key); return raw ? (JSON.parse(raw) as T) : fallback } catch { return fallback }
}
function writeJson(key: string, value: unknown, store: Store | null = defaultStore()) { try { store?.setItem(key, JSON.stringify(value)) } catch { /* quota / private mode */ } }
const uid = () => Math.random().toString(36).slice(2, 10) + Date.now().toString(36)
const cleanName = (s: unknown, max = 40) => (typeof s === 'string' ? s.trim().slice(0, max) : '')
const sameName = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase()

// ------------------------------------------------------------------ saved themes
export interface UserTheme { id: string; name: string; mode: string; bg: string; line: string; accent: string; gs: string; ge: string; pixelSize: number }
export const USER_THEMES_KEY = 'core-sx-user-themes'
export const MAX_USER_THEMES = 40
const isColor = (v: unknown): v is string => typeof v === 'string' && /^#[0-9a-fA-F]{3,8}$/.test(v)

export function sanitizeTheme(t: any): UserTheme | null {
  if (!t || typeof t !== 'object') return null
  const name = cleanName(t.name)
  if (!name || typeof t.id !== 'string' || !t.id || typeof t.mode !== 'string' || !t.mode) return null
  if (![t.bg, t.line, t.accent, t.gs, t.ge].every(isColor)) return null
  const px = Number(t.pixelSize)
  return { id: t.id, name, mode: t.mode, bg: t.bg, line: t.line, accent: t.accent, gs: t.gs, ge: t.ge, pixelSize: Number.isFinite(px) ? Math.min(12, Math.max(2, Math.round(px))) : 6 }
}
export function loadUserThemes(store?: Store | null): UserTheme[] {
  const raw = readJson<unknown>(USER_THEMES_KEY, [], store)
  return (Array.isArray(raw) ? raw : []).map(sanitizeTheme).filter((x): x is UserTheme => !!x)
}
export const saveUserThemes = (list: UserTheme[], store?: Store | null) => writeJson(USER_THEMES_KEY, list, store)
/** Same name (case-insensitive) overwrites in place; a new name goes to the front. Returns a new list. */
export function upsertUserTheme(list: UserTheme[], input: Omit<UserTheme, 'id'>, makeId: () => string = uid): UserTheme[] {
  const name = cleanName(input.name)
  if (!name) return list
  const i = list.findIndex((t) => sameName(t.name, name))
  const next = sanitizeTheme({ ...input, name, id: i >= 0 ? list[i].id : makeId() })
  if (!next) return list
  if (i >= 0) return list.map((t, k) => (k === i ? next : t))
  return [next, ...list].slice(0, MAX_USER_THEMES)
}
export const removeUserTheme = (list: UserTheme[], id: string) => list.filter((t) => t.id !== id)

// ------------------------------------------------------------------ personal FX presets
export interface FxUserPreset { id: string; name: string; p: Record<string, number> }
export type FxUserPresets = Partial<Record<FxType, FxUserPreset[]>>
export const FX_USER_PRESETS_KEY = 'core-sx-fx-user-presets'
export const MAX_FX_USER_PRESETS = 60
const isFxType = (t: unknown): t is FxType => typeof t === 'string' && t in FX_DEFS

/** Keeps only the effect's own parameters, finite numbers, clamped to their range. */
export function sanitizeFxParams(type: FxType, p: unknown): Record<string, number> {
  const out: Record<string, number> = {}
  if (!p || typeof p !== 'object') return out
  for (const spec of FX_DEFS[type].params) {
    const v = Number((p as Record<string, unknown>)[spec.key])
    if ((p as Record<string, unknown>)[spec.key] !== undefined && Number.isFinite(v)) out[spec.key] = Math.min(spec.max, Math.max(spec.min, v))
  }
  return out
}
export function loadFxUserPresets(store?: Store | null): FxUserPresets {
  const raw = readJson<any>(FX_USER_PRESETS_KEY, {}, store), out: FxUserPresets = {}
  if (!raw || typeof raw !== 'object') return out
  for (const [t, list] of Object.entries(raw)) {
    if (!isFxType(t) || !Array.isArray(list)) continue
    const ok = list.filter((x: any) => x && typeof x.id === 'string' && cleanName(x.name)).map((x: any) => ({ id: x.id as string, name: cleanName(x.name), p: sanitizeFxParams(t, x.p) }))
    if (ok.length) out[t] = ok
  }
  return out
}
export const saveFxUserPresets = (m: FxUserPresets, store?: Store | null) => writeJson(FX_USER_PRESETS_KEY, m, store)
export function upsertFxUserPreset(m: FxUserPresets, type: FxType, name: string, params: Record<string, number>, makeId: () => string = uid): FxUserPresets {
  const n = cleanName(name); if (!n) return m
  const list = m[type] ?? [], i = list.findIndex((x) => sameName(x.name, n))
  const item: FxUserPreset = { id: i >= 0 ? list[i].id : makeId(), name: n, p: sanitizeFxParams(type, params) }
  const next = i >= 0 ? list.map((x, k) => (k === i ? item : x)) : [...list, item].slice(0, MAX_FX_USER_PRESETS)
  return { ...m, [type]: next }
}
export function removeFxUserPreset(m: FxUserPresets, type: FxType, id: string): FxUserPresets {
  const next = (m[type] ?? []).filter((x) => x.id !== id), out = { ...m }
  if (next.length) out[type] = next; else delete out[type]
  return out
}

// ------------------------------------------------------------------ FX parameter clipboard
export interface FxClip { type: FxType; p: Record<string, number> }
export const FX_CLIP_KEY = 'core-sx-fx-clipboard'
export const FX_CLIP_EVENT = 'sx-fx-clip'
export const copyFxParams = (slot: { type: FxType; p: Record<string, number> }): FxClip => ({ type: slot.type, p: sanitizeFxParams(slot.type, withDefaults(slot.type, slot.p)) })
export const canPasteFx = (clip: FxClip | null, slot: { type: FxType }) => !!clip && clip.type === slot.type
/** Returns the slot with the copied parameters; id, on/off state and position are untouched. */
export function pasteFxParams<T extends { type: FxType; p: Record<string, number> }>(clip: FxClip, slot: T): T {
  return canPasteFx(clip, slot) ? { ...slot, p: { ...withDefaults(slot.type, undefined), ...clip.p } } : slot
}
export function loadFxClip(store?: Store | null): FxClip | null {
  const raw = readJson<any>(FX_CLIP_KEY, null, store)
  return raw && isFxType(raw.type) ? { type: raw.type, p: sanitizeFxParams(raw.type, raw.p) } : null
}
export function saveFxClip(clip: FxClip, store?: Store | null) {
  writeJson(FX_CLIP_KEY, clip, store)
  try { if (typeof window !== 'undefined') window.dispatchEvent(new CustomEvent(FX_CLIP_EVENT)) } catch { /* no DOM */ }
}

// ------------------------------------------------------------------ UI sounds on / off
export const SOUND_ENABLED_KEY = 'core-sx-sound-enabled'
/** Default on; stored as '0' / '1'. */
export const loadSoundEnabled = (store: Store | null = defaultStore()) => { try { return store?.getItem(SOUND_ENABLED_KEY) !== '0' } catch { return true } }
export const saveSoundEnabled = (on: boolean, store: Store | null = defaultStore()) => { try { store?.setItem(SOUND_ENABLED_KEY, on ? '1' : '0') } catch { /* ignore */ } }

// ------------------------------------------------------------------ stage mode (SPD Pad page): UI sounds off, one key
export const STAGE_MODE_KEY = 'core-sx-stage-mode'
export const STAGE_MODE_EVENT = 'sx-stage-mode'
export const loadStageMode = (store: Store | null = defaultStore()) => { try { return store?.getItem(STAGE_MODE_KEY) === '1' } catch { return false } }
export function saveStageMode(on: boolean, store: Store | null = defaultStore()) {
  try { store?.setItem(STAGE_MODE_KEY, on ? '1' : '0') } catch { /* ignore */ }
  try { if (typeof window !== 'undefined') window.dispatchEvent(new CustomEvent(STAGE_MODE_EVENT)) } catch { /* no DOM */ }
}
/** UI sounds are heard only when their own switch is on AND stage mode is off. */
export const uiSoundsAllowed = (store: Store | null = defaultStore()) => loadSoundEnabled(store) && !loadStageMode(store)
export const STAGE_SHORTCUT_KEY = 's'
export function isTypingTarget(t: unknown): boolean {
  const e = t as { tagName?: string; isContentEditable?: boolean } | null
  const tag = (e?.tagName || '').toUpperCase()
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || !!e?.isContentEditable
}
/** Plain S (no ⌘ / Ctrl / Alt, not auto-repeat, not while typing in a field). ⌘S stays "save kit". */
export function isStageShortcut(e: { key: string; metaKey: boolean; ctrlKey: boolean; altKey: boolean; repeat: boolean; target: unknown }): boolean {
  return e.key.toLowerCase() === STAGE_SHORTCUT_KEY && !e.metaKey && !e.ctrlKey && !e.altKey && !e.repeat && !isTypingTarget(e.target)
}

// ------------------------------------------------------------------ double-click a slider → default
/** `data-default` → a value inside [min, max] snapped to `step`; null when there is no usable default. */
export function parseSliderDefault(attr: string | null | undefined, min: number, max: number, step: number): number | null {
  if (attr == null || attr === '') return null
  const v = Number(attr); if (!Number.isFinite(v)) return null
  const clamped = Math.min(max, Math.max(min, v))
  if (!(step > 0)) return clamped
  const snapped = min + Math.round((clamped - min) / step) * step
  return Number(Math.min(max, snapped).toFixed(6))
}
/** Sets a range input to its `data-default` and fires `input` so React's onChange runs. */
export function resetRangeInput(input: HTMLInputElement): boolean {
  const min = Number(input.min || 0), max = Number(input.max || 100), step = Number(input.step || 1)
  const def = parseSliderDefault(input.getAttribute('data-default'), min, max, step)
  if (def == null) return false
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set
  if (setter) setter.call(input, String(def)); else input.value = String(def)
  input.dispatchEvent(new Event('input', { bubbles: true }))
  return true
}
export function installSliderDoubleClickReset(doc: Document = document): () => void {
  const onDbl = (e: MouseEvent) => {
    const t = e.target
    if (t instanceof HTMLInputElement && t.type === 'range' && resetRangeInput(t)) { e.preventDefault(); e.stopPropagation() }
  }
  doc.addEventListener('dblclick', onDbl, true)
  return () => doc.removeEventListener('dblclick', onDbl, true)
}

// ------------------------------------------------------------------ translations for the new strings (zh-TW is the key)
export const USER_FEATURE_L10N: Record<string, { en: string; ja: string; ko: string }> = {
  '我的配色': { en: 'My themes', ja: 'マイテーマ', ko: '내 테마' },
  '主題名稱': { en: 'Theme name', ja: 'テーマ名', ko: '테마 이름' },
  '儲存目前配色': { en: 'Save current colors', ja: '現在の配色を保存', ko: '현재 색상 저장' },
  '尚未儲存任何配色': { en: 'No saved themes yet', ja: '保存したテーマはありません', ko: '저장된 테마가 없습니다' },
  '刪除': { en: 'Delete', ja: '削除', ko: '삭제' },
  '介面音效': { en: 'UI sounds', ja: 'UIサウンド', ko: 'UI 사운드' },
  '演出時請關閉': { en: 'Turn off during a performance', ja: '本番中はオフにしてください', ko: '공연 중에는 꺼 두세요' },
  '複製參數': { en: 'Copy settings', ja: 'パラメータをコピー', ko: '설정 복사' },
  '貼上參數': { en: 'Paste settings', ja: 'パラメータを貼り付け', ko: '설정 붙여넣기' },
  '只能貼到相同種類的效果器': { en: 'Only into the same effect type', ja: '同じ種類のエフェクトにのみ貼り付け可', ko: '같은 종류의 이펙트에만 붙여넣기' },
  '儲存為我的預設…': { en: 'Save as my preset…', ja: 'マイプリセットとして保存…', ko: '내 프리셋으로 저장…' },
  '刪除我的預設': { en: 'Delete my preset', ja: 'マイプリセットを削除', ko: '내 프리셋 삭제' },
  '我的預設': { en: 'My presets', ja: 'マイプリセット', ko: '내 프리셋' },
  '預設名稱': { en: 'Preset name', ja: 'プリセット名', ko: '프리셋 이름' },
  '儲存': { en: 'Save', ja: '保存', ko: '저장' },
  '取消': { en: 'Cancel', ja: 'キャンセル', ko: '취소' },
  '俐方體 11 號（像素中文）': { en: 'Cubic 11 (pixel CJK)', ja: 'Cubic 11（ピクセル中華フォント）', ko: 'Cubic 11 (픽셀 중국어)' },
  '源泉圓體': { en: 'GenSen Rounded (TW)', ja: '源泉丸ゴシック（TW）', ko: '겐센 라운드 (TW)' },
  '台北黑體': { en: 'Taipei Sans TC', ja: '台北黑体（Taipei Sans TC）', ko: '타이베이 산스 TC' },
  '設定會立即生效；音訊輸出需按「套用」。': { en: 'Settings apply instantly; audio output needs Apply.', ja: '設定はすぐに反映されます（オーディオ出力は「適用」が必要）。', ko: '설정은 즉시 적용됩니다 (오디오 출력은 「적용」 필요).' },
  '可先選風格與推薦配色，再自行調整 RGB / HEX；設定會立即生效。': { en: 'Pick a style and a recommended palette, then fine-tune RGB / HEX. Changes apply instantly.', ja: 'スタイルとおすすめ配色を選んでから RGB / HEX を調整できます。変更はすぐに反映されます。', ko: '스타일과 추천 색상을 고른 뒤 RGB / HEX를 조정하세요. 변경은 즉시 적용됩니다.' },
  '已變更，按「套用」後才會切換音訊輸出': { en: 'Changed — press Apply to switch the audio output', ja: '変更あり：「適用」でオーディオ出力を切り替えます', ko: '변경됨 — 「적용」을 누르면 오디오 출력이 전환됩니다' },
  '變更輸出裝置後，需按「套用」才會生效': { en: 'After changing the output, press Apply to take effect', ja: '出力を変更したら「適用」を押してください', ko: '출력을 바꾼 뒤 「적용」을 눌러야 적용됩니다' },
  '舞台模式': { en: 'Stage mode', ja: 'ステージモード', ko: '스테이지 모드' },
  '舞台模式：關閉所有介面音效，避免演出時發出聲音。快捷鍵 S': { en: 'Stage mode: mutes all UI sounds so nothing plays during a show. Shortcut: S', ja: 'ステージモード：UIサウンドをすべてミュートします。ショートカット：S', ko: '스테이지 모드: 모든 UI 사운드를 끕니다. 단축키: S' },
  '舞台模式開啟時一律靜音': { en: 'Always silent while stage mode is on', ja: 'ステージモード中は常にミュート', ko: '스테이지 모드 중에는 항상 무음' },
  '點兩下重設為預設值': { en: 'Double-click to reset', ja: 'ダブルクリックでリセット', ko: '더블클릭하여 초기화' },
}
