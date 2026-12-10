export interface TransferAudioFile {
  name: string
  path: string
  size: number
  extension: string
  duration?: number
}

export interface TransferPadLayer {
  filePath?: string
  fileName?: string
  sourceId?: string
  volume: number
  pan: number
  fx?: unknown[]
}

export type TransferPadAction = 'audio' | 'metronome_toggle' | 'song_prev' | 'song_next'

export interface TransferAssignment {
  filePath?: string
  fileName?: string
  sourceId?: string
  action?: TransferPadAction
  main: TransferPadLayer
  sub: TransferPadLayer
  midiNote: number
  midiChannel?: number
}

export interface TransferKitPreset {
  id: string
  name: string
  createdAt: string
  updatedAt: string
  assignments: TransferAssignment[]
  learnMap: number[]
  editSettings: Record<string, any>
}

export interface MissingAudioUsage {
  padIndex: number
  layer: 'main' | 'sub'
  oldPath: string
  fileName: string
}

export interface MissingAudioEntry {
  id: string
  fileName: string
  oldPath: string
  usages: MissingAudioUsage[]
}

export type MissingAudioResolution =
  | { action: 'relink'; file: TransferAudioFile }
  | { action: 'skip' }

function baseName(p: string | undefined): string {
  if (!p) return ''
  const clean = p.replace(/\\/g, '/')
  return clean.split('/').pop() || ''
}

function normalizeLayer(raw: any): TransferPadLayer {
  return {
    volume: typeof raw?.volume === 'number' && Number.isFinite(raw.volume) ? raw.volume : 100,
    pan: typeof raw?.pan === 'number' && Number.isFinite(raw.pan) ? raw.pan : 0,
    ...(typeof raw?.filePath === 'string' && raw.filePath ? { filePath: raw.filePath } : {}),
    ...(typeof raw?.fileName === 'string' && raw.fileName ? { fileName: raw.fileName } : {}),
    ...(typeof raw?.sourceId === 'string' && raw.sourceId ? { sourceId: raw.sourceId } : {}),
    ...(Array.isArray(raw?.fx) ? { fx: structuredClone(raw.fx) } : {}),
  }
}

export function normalizeKitPreset(raw: any, makeId: () => string = () => crypto.randomUUID()): TransferKitPreset | null {
  if (!raw || typeof raw !== 'object') return null
  const name = typeof raw.name === 'string' && raw.name.trim() ? raw.name.trim() : ''
  if (!name) return null
  const now = new Date().toISOString()
  const rawAssigns = Array.isArray(raw.assignments) ? raw.assignments : []
  const assignments: TransferAssignment[] = Array.from({ length: 10 }, (_, i) => {
    const a = rawAssigns[i] || {}
    const main = normalizeLayer(a.main)
    if (!main.filePath && typeof a.filePath === 'string' && a.filePath) {
      main.filePath = a.filePath
      if (!main.fileName && typeof a.fileName === 'string') main.fileName = a.fileName
      if (!main.sourceId && typeof a.sourceId === 'string') main.sourceId = a.sourceId
    }
    const sub = normalizeLayer(a.sub)
    const midiNote = typeof a.midiNote === 'number' && Number.isFinite(a.midiNote) ? a.midiNote : 36 + i
    const action: TransferPadAction | undefined =
      a.action === 'metronome_toggle' || a.action === 'song_prev' || a.action === 'song_next' ? a.action : undefined
    return {
      main,
      sub,
      midiNote,
      ...(action ? { action } : {}),
      ...(main.filePath ? { filePath: main.filePath } : {}),
      ...(main.fileName ? { fileName: main.fileName } : {}),
      ...(main.sourceId ? { sourceId: main.sourceId } : {}),
      ...(typeof a.midiChannel === 'number' && Number.isFinite(a.midiChannel) ? { midiChannel: a.midiChannel } : {}),
    }
  })
  const learnMap = Array.from({ length: 10 }, (_, i) => {
    const n = Array.isArray(raw.learnMap) ? Number(raw.learnMap[i]) : NaN
    return Number.isFinite(n) ? n : assignments[i].midiNote
  })
  const editSettings: Record<string, any> =
    raw.editSettings && typeof raw.editSettings === 'object' ? structuredClone(raw.editSettings) : {}
  return {
    id: typeof raw.id === 'string' && raw.id.trim() ? raw.id.trim() : makeId(),
    name,
    createdAt: typeof raw.createdAt === 'string' && raw.createdAt ? raw.createdAt : now,
    updatedAt: typeof raw.updatedAt === 'string' && raw.updatedAt ? raw.updatedAt : now,
    assignments,
    learnMap,
    editSettings,
  }
}

export function parseImportedKitFiles(
  files: Array<{ name: string; content: string }>,
  makeId: () => string = () => crypto.randomUUID(),
): TransferKitPreset[] {
  const out: TransferKitPreset[] = []
  const seenIds = new Set<string>()
  const pushKit = (raw: any) => {
    const norm = normalizeKitPreset(raw, makeId)
    if (!norm) return
    if (seenIds.has(norm.id)) return
    seenIds.add(norm.id)
    out.push(norm)
  }

  const manifest = files.find((f) => f.name.toLowerCase() === 'manifest.json')
  if (manifest) {
    try {
      const parsed = JSON.parse(manifest.content)
      if (Array.isArray(parsed?.kits)) {
        for (const item of parsed.kits) pushKit(item)
      }
    } catch {
      // Fall through to individual kit JSON files
    }
  }

  for (const f of files) {
    if (f.name.toLowerCase() === 'manifest.json') continue
    try {
      const parsed = JSON.parse(f.content)
      if (Array.isArray(parsed)) {
        for (const item of parsed) pushKit(item)
      } else if (Array.isArray(parsed?.kits)) {
        for (const item of parsed.kits) pushKit(item)
      } else {
        pushKit(parsed)
      }
    } catch {
      // Ignore malformed json
    }
  }
  return out
}

export function mergeImportedKits(
  existing: TransferKitPreset[],
  imported: TransferKitPreset[],
): { merged: TransferKitPreset[]; added: number; updated: number } {
  const next = existing.map((k) => structuredClone(k))
  let added = 0
  let updated = 0
  for (const item of imported) {
    const byId = next.findIndex((k) => k.id === item.id)
    if (byId >= 0) {
      next[byId] = structuredClone(item)
      updated++
      continue
    }
    const byName = next.findIndex((k) => k.name.trim().toLowerCase() === item.name.trim().toLowerCase())
    if (byName >= 0) {
      next[byName] = { ...structuredClone(item), id: next[byName].id }
      updated++
      continue
    }
    next.push(structuredClone(item))
    added++
  }
  return { merged: next, added, updated }
}

function migrateEditKey(
  editSettings: Record<string, any>,
  padIndex: number,
  layer: 'main' | 'sub',
  oldPath: string,
  newPath: string,
) {
  if (!oldPath || oldPath === newPath) return
  const oldKey = `${padIndex}:${layer}:${oldPath}`
  const newKey = `${padIndex}:${layer}:${newPath}`
  if (oldKey in editSettings) {
    if (!(newKey in editSettings)) editSettings[newKey] = editSettings[oldKey]
    delete editSettings[oldKey]
  }
}

export async function matchKitAudioFiles(
  preset: TransferKitPreset,
  libraryFiles: TransferAudioFile[],
  existsFn: (path: string) => Promise<boolean>,
): Promise<{ matchedPreset: TransferKitPreset; autoLinkedCount: number; missing: MissingAudioEntry[] }> {
  const next = structuredClone(preset)
  let autoLinkedCount = 0
  const missingMap = new Map<string, MissingAudioEntry>()

  const libByLowerName = new Map<string, TransferAudioFile>()
  for (const lf of libraryFiles) {
    const key = (lf.name || baseName(lf.path)).toLowerCase()
    if (key && !libByLowerName.has(key)) libByLowerName.set(key, lf)
  }

  for (let i = 0; i < next.assignments.length; i++) {
    const a = next.assignments[i]
    for (const layer of ['main', 'sub'] as const) {
      const l = a[layer]
      const oldPath = l.filePath || (layer === 'main' ? a.filePath : undefined) || ''
      const fileName = l.fileName || (layer === 'main' ? a.fileName : undefined) || baseName(oldPath)
      if (!oldPath && !fileName) continue

      if (oldPath && (await existsFn(oldPath))) {
        continue
      }

      const candidate = fileName ? libByLowerName.get(fileName.toLowerCase()) : undefined
      if (candidate) {
        l.filePath = candidate.path
        l.fileName = candidate.name
        if (layer === 'main') {
          a.filePath = candidate.path
          a.fileName = candidate.name
        }
        migrateEditKey(next.editSettings, i, layer, oldPath, candidate.path)
        autoLinkedCount++
        continue
      }

      const missingKey = (oldPath || fileName).toLowerCase()
      const existing = missingMap.get(missingKey)
      const usage: MissingAudioUsage = { padIndex: i, layer, oldPath, fileName: fileName || baseName(oldPath) || 'Audio' }
      if (existing) {
        existing.usages.push(usage)
      } else {
        missingMap.set(missingKey, {
          id: missingKey,
          fileName: usage.fileName,
          oldPath,
          usages: [usage],
        })
      }
    }
  }

  return {
    matchedPreset: next,
    autoLinkedCount,
    missing: Array.from(missingMap.values()),
  }
}

export function applyMissingAudioResolutions(
  preset: TransferKitPreset,
  missing: MissingAudioEntry[],
  resolutions: Record<string, MissingAudioResolution>,
): TransferKitPreset {
  const next = structuredClone(preset)
  for (const entry of missing) {
    const res = resolutions[entry.id] || { action: 'skip' as const }
    for (const usage of entry.usages) {
      const a = next.assignments[usage.padIndex]
      if (!a) continue
      if (res.action === 'relink') {
        a[usage.layer].filePath = res.file.path
        a[usage.layer].fileName = res.file.name
        if (usage.layer === 'main') {
          a.filePath = res.file.path
          a.fileName = res.file.name
        }
        migrateEditKey(next.editSettings, usage.padIndex, usage.layer, usage.oldPath, res.file.path)
      } else {
        a[usage.layer] = { volume: 100, pan: 0 }
        if (usage.layer === 'main') {
          delete a.filePath
          delete a.fileName
          delete a.sourceId
        }
        if (usage.oldPath) {
          delete next.editSettings[`${usage.padIndex}:${usage.layer}:${usage.oldPath}`]
        }
      }
    }
  }
  return next
}
