export type MetronomeSoundPresetId = 'rw200_1' | 'rw200_2'
export type NoteValueId = '1/4' | '1/8' | '1/8t' | '1/16'
export type MetronomeClickKind = 'accent' | 'beat' | 'sub'

export interface MetronomeSettings {
  bpm: number
  beats: number
  unit: 4 | 8
  noteValue: NoteValueId
  everyBeatAccent: boolean
  soundPreset: MetronomeSoundPresetId
  pitch: number
  volume: number
  monitorOnly: boolean
}

export interface MetronomeSoundUserPreset {
  id: string
  name: string
  soundPreset: MetronomeSoundPresetId
  pitch: number
  volume: number
  createdAt: string
}

export interface SetlistSong {
  id: string
  title: string
  bpm: number
  beats: number
  unit: 4 | 8
  noteValue: NoteValueId
  everyBeatAccent: boolean
}

export interface SetlistPlaylist {
  id: string
  name: string
  songs: SetlistSong[]
  updatedAt: string
}

export const METRONOME_SETTINGS_KEY = 'core-sx-metronome-settings'
export const METRONOME_SOUND_PRESETS_KEY = 'core-sx-metronome-sound-presets'
export const METRONOME_SETLISTS_KEY = 'core-sx-metronome-setlists'

export const DEFAULT_METRONOME_SETTINGS: MetronomeSettings = {
  bpm: 120,
  beats: 4,
  unit: 4,
  noteValue: '1/4',
  everyBeatAccent: false,
  soundPreset: 'rw200_1',
  pitch: 0,
  volume: 85,
  monitorOnly: false,
}

export const RW200_SOUND_DEFAULTS: Array<{ id: MetronomeSoundPresetId; pitch: number }> = [
  { id: 'rw200_1', pitch: 0 },
  { id: 'rw200_2', pitch: 0 },
]

export function clampNum(n: number, lo: number, hi: number): number {
  if (!Number.isFinite(n)) return lo
  return Math.max(lo, Math.min(hi, n))
}

export function clampBpm(n: number): number {
  if (!Number.isFinite(n)) return DEFAULT_METRONOME_SETTINGS.bpm
  return Math.round(clampNum(n, 30, 300) * 100) / 100
}

/** Steps BPM strictly by a hovered place-value weight (100, 10, 1, 0.1, 0.01), carrying/borrowing across digits automatically. */
export function stepBpmAtPlace(bpm: number, placeStep: number, deltaSteps: number): number {
  const safe = clampBpm(bpm)
  if (!Number.isFinite(placeStep) || placeStep <= 0 || !Number.isFinite(deltaSteps) || deltaSteps === 0) {
    return safe
  }
  const scaled = Math.round(safe * 100) + Math.round(placeStep * 100) * Math.trunc(deltaSteps)
  return clampBpm(scaled / 100)
}

export function normalizeMetronomeSettings(raw: Partial<MetronomeSettings> | null | undefined): MetronomeSettings {
  const s = raw || {}
  return {
    bpm: clampBpm(Number(s.bpm ?? DEFAULT_METRONOME_SETTINGS.bpm)),
    beats: Math.round(clampNum(Number(s.beats ?? DEFAULT_METRONOME_SETTINGS.beats), 1, 16)),
    unit: s.unit === 8 ? 8 : 4,
    noteValue: s.noteValue === '1/8' || s.noteValue === '1/8t' || s.noteValue === '1/16' ? s.noteValue : '1/4',
    everyBeatAccent: !!s.everyBeatAccent,
    soundPreset: s.soundPreset === 'rw200_2' ? 'rw200_2' : 'rw200_1',
    pitch: clampNum(Number(s.pitch ?? 0), -12, 12),
    volume: Math.round(clampNum(Number(s.volume ?? DEFAULT_METRONOME_SETTINGS.volume), 0, 100)),
    monitorOnly: !!s.monitorOnly,
  }
}

export function subdivisionsForNoteValue(noteValue: NoteValueId): number {
  switch (noteValue) {
    case '1/8': return 2
    case '1/8t': return 3
    case '1/16': return 4
    case '1/4':
    default: return 1
  }
}

export function stepIntervalSeconds(bpm: number, noteValue: NoteValueId): number {
  const safeBpm = clampNum(bpm, 30, 300)
  const sub = subdivisionsForNoteValue(noteValue)
  return (60 / safeBpm) / sub
}

export function classifyMetronomeStep(
  beatIndex: number,
  subIndex: number,
  everyBeatAccent: boolean,
): MetronomeClickKind {
  if (subIndex === 0) {
    return beatIndex === 0 || everyBeatAccent ? 'accent' : 'beat'
  }
  return 'sub'
}

export function stepSetlistSong(
  songs: SetlistSong[],
  currentSongId: string | null,
  delta: -1 | 1,
): SetlistSong | null {
  if (!songs.length) return null
  const idx = currentSongId ? songs.findIndex((s) => s.id === currentSongId) : -1
  if (idx < 0) {
    return delta >= 0 ? songs[0] : songs[songs.length - 1]
  }
  const nextIdx = (idx + delta + songs.length) % songs.length
  return songs[nextIdx] || null
}

export function normalizeSetlistSong(raw: Partial<SetlistSong> | null | undefined, idx = 0): SetlistSong {
  const s = raw || {}
  return {
    id: typeof s.id === 'string' && s.id ? s.id : `song-${idx + 1}`,
    title: typeof s.title === 'string' && s.title.trim() ? s.title.trim() : `Track ${idx + 1}`,
    bpm: clampBpm(Number(s.bpm ?? 120)),
    beats: Math.round(clampNum(Number(s.beats ?? 4), 1, 16)),
    unit: s.unit === 8 ? 8 : 4,
    noteValue: s.noteValue === '1/8' || s.noteValue === '1/8t' || s.noteValue === '1/16' ? s.noteValue : '1/4',
    everyBeatAccent: !!s.everyBeatAccent,
  }
}

export function createDefaultSetlist(): SetlistPlaylist {
  return {
    id: 'setlist-default',
    name: 'Live Set 1',
    updatedAt: new Date().toISOString(),
    songs: [
      { id: 'song-1', title: 'Song 1', bpm: 120, beats: 4, unit: 4, noteValue: '1/4', everyBeatAccent: false },
      { id: 'song-2', title: 'Song 2', bpm: 92, beats: 4, unit: 4, noteValue: '1/8', everyBeatAccent: true },
    ],
  }
}

export function playWebAudioClick(
  ctx: AudioContext,
  dest: AudioNode,
  kind: MetronomeClickKind,
  preset: MetronomeSoundPresetId,
  pitchSt: number,
  volume: number,
  time = ctx.currentTime,
) {
  const mul = Math.pow(2, clampNum(pitchSt, -12, 12) / 12)
  const vol = clampNum(volume / 100, 0, 1)
  if (vol <= 0.001) return
  const baseHz = preset === 'rw200_2'
    ? (kind === 'accent' ? 1380 : kind === 'sub' ? 720 : 960)
    : (kind === 'accent' ? 1620 : kind === 'sub' ? 840 : 1100)
  const dur = preset === 'rw200_2'
    ? (kind === 'accent' ? 0.036 : kind === 'sub' ? 0.022 : 0.028)
    : (kind === 'accent' ? 0.030 : kind === 'sub' ? 0.018 : 0.024)
  const level = (kind === 'accent' ? 0.85 : kind === 'sub' ? 0.40 : 0.64) * vol
  const freq = baseHz * mul

  const osc1 = ctx.createOscillator()
  const osc2 = ctx.createOscillator()
  const gain = ctx.createGain()
  if (preset === 'rw200_2') {
    osc1.type = 'sine'
    osc2.type = 'triangle'
    osc1.frequency.setValueAtTime(freq, time)
    osc2.frequency.setValueAtTime(freq * 1.48, time)
  } else {
    osc1.type = 'square'
    osc2.type = 'sine'
    osc1.frequency.setValueAtTime(freq, time)
    osc2.frequency.setValueAtTime(freq * 2, time)
  }
  gain.gain.setValueAtTime(0.0001, time)
  gain.gain.linearRampToValueAtTime(level, time + 0.0012)
  gain.gain.exponentialRampToValueAtTime(0.0001, time + dur)
  osc1.connect(gain)
  osc2.connect(gain)
  gain.connect(dest)
  osc1.start(time)
  osc2.start(time)
  osc1.stop(time + dur + 0.005)
  osc2.stop(time + dur + 0.005)
}

export interface MetronomePulse {
  seq: number
  beat: number
  sub: number
  kind: MetronomeClickKind
}

let currentPulse: MetronomePulse | null = null
const pulseListeners = new Set<(p: MetronomePulse | null) => void>()

export function getMetronomePulse(): MetronomePulse | null {
  return currentPulse
}

export function publishMetronomePulse(next: MetronomePulse | null) {
  if (
    currentPulse?.seq === next?.seq &&
    currentPulse?.beat === next?.beat &&
    currentPulse?.sub === next?.sub &&
    currentPulse?.kind === next?.kind
  ) {
    return
  }
  currentPulse = next
  pulseListeners.forEach((fn) => fn(next))
}

export function subscribeMetronomePulse(fn: (p: MetronomePulse | null) => void): () => void {
  pulseListeners.add(fn)
  return () => {
    pulseListeners.delete(fn)
  }
}

export interface MetronomeChannelOption {
  value: string
  label: string
  kind: 'pair' | 'mono'
}

function isCustomChannelName(name: string | undefined, idx: number): name is string {
  const n = (name || '').trim()
  if (!n) return false
  if (n === String(idx + 1) || n === `Out ${idx + 1}`) return false
  return true
}

export function formatChannelPairLabel(pairIndex: number, channelNames?: string[]): string {
  const l = pairIndex * 2
  const r = l + 1
  const nl = channelNames?.[l]
  const nr = channelNames?.[r]
  if (isCustomChannelName(nl, l) || isCustomChannelName(nr, r)) {
    return `${l + 1}–${r + 1} · ${nl || `Out ${l + 1}`} / ${nr || `Out ${r + 1}`}`
  }
  return `${l + 1}–${r + 1}`
}

export function buildMetronomeChannelOptions(
  channels: number,
  channelNames?: string[],
): { pairs: MetronomeChannelOption[]; monos: MetronomeChannelOption[] } {
  const total = Math.max(1, Math.min(32, Math.floor(channels || 2)))
  const pairCount = Math.floor(total / 2)
  const pairs: MetronomeChannelOption[] = Array.from({ length: pairCount }, (_, k) => ({
    value: `pair:${k}`,
    label: formatChannelPairLabel(k, channelNames),
    kind: 'pair',
  }))
  const monos: MetronomeChannelOption[] = Array.from({ length: total }, (_, i) => {
    const raw = channelNames?.[i]
    const label = isCustomChannelName(raw, i) ? `Ch ${i + 1} · ${raw}` : `Ch ${i + 1}`
    return {
      value: `mono:${i}`,
      label,
      kind: 'mono',
    }
  })
  return { pairs, monos }
}

export function normalizeMetronomeChannel(channel: string | undefined, channels: number): string {
  const total = Math.max(1, Math.min(32, Math.floor(channels || 2)))
  const s = (channel || '').trim()
  if (s.startsWith('mono:')) {
    const ch = Math.floor(Number(s.slice(5)))
    if (Number.isFinite(ch) && ch >= 0 && ch < total) return `mono:${ch}`
  }
  if (s.startsWith('pair:')) {
    const p = Math.floor(Number(s.slice(5)))
    const pairCount = Math.floor(total / 2)
    if (Number.isFinite(p) && p >= 0 && p < pairCount) return `pair:${p}`
  }
  return total >= 2 ? 'pair:0' : 'mono:0'
}

export const SETLIST_TRANSFER_FORMAT = 'core-sx-setlist'

export function normalizeSetlistPlaylist(
  raw: any,
  idx = 0,
  makeId: () => string = () => crypto.randomUUID(),
): SetlistPlaylist | null {
  if (!raw || typeof raw !== 'object') return null
  const rawSongs = Array.isArray(raw.songs) ? raw.songs : null
  if (!rawSongs) return null
  const name = typeof raw.name === 'string' && raw.name.trim() ? raw.name.trim() : `Imported Setlist ${idx + 1}`
  const songs = rawSongs
    .filter((s: unknown) => s && typeof s === 'object')
    .map((s: any, i: number) => normalizeSetlistSong(s, i))
  return {
    id: typeof raw.id === 'string' && raw.id.trim() ? raw.id.trim() : makeId(),
    name,
    songs,
    updatedAt: typeof raw.updatedAt === 'string' && raw.updatedAt ? raw.updatedAt : new Date().toISOString(),
  }
}

export function serializeSetlistExport(setlists: SetlistPlaylist[]): string {
  return JSON.stringify(
    {
      format: SETLIST_TRANSFER_FORMAT,
      version: 1,
      exportedAt: new Date().toISOString(),
      setlists,
    },
    null,
    2,
  )
}

export function parseImportedSetlists(
  rawText: string,
  makeId: () => string = () => crypto.randomUUID(),
): SetlistPlaylist[] {
  let parsed: any
  try {
    parsed = JSON.parse(rawText)
  } catch {
    throw new Error('歌單檔案不是有效的 JSON 格式')
  }
  const candidates: any[] = Array.isArray(parsed)
    ? parsed
    : Array.isArray(parsed?.setlists)
      ? parsed.setlists
      : parsed?.setlist
        ? [parsed.setlist]
        : Array.isArray(parsed?.songs)
          ? [parsed]
          : []
  const out: SetlistPlaylist[] = []
  for (let i = 0; i < candidates.length; i++) {
    const norm = normalizeSetlistPlaylist(candidates[i], i, makeId)
    if (norm) out.push(norm)
  }
  if (!out.length) {
    throw new Error('檔案內沒有可匯入的有效歌單')
  }
  return out
}

export function mergeImportedSetlists(
  existing: SetlistPlaylist[],
  imported: SetlistPlaylist[],
  makeId: () => string = () => crypto.randomUUID(),
): { next: SetlistPlaylist[]; addedIds: string[] } {
  const usedIds = new Set(existing.map((p) => p.id))
  const added: SetlistPlaylist[] = []
  const addedIds: string[] = []
  for (const pl of imported) {
    let id = pl.id
    while (!id || usedIds.has(id)) {
      id = makeId()
    }
    usedIds.add(id)
    const cloned: SetlistPlaylist = {
      ...pl,
      id,
      songs: pl.songs.map((s) => ({ ...s })),
      updatedAt: new Date().toISOString(),
    }
    added.push(cloned)
    addedIds.push(id)
  }
  return { next: [...added, ...existing], addedIds }
}
