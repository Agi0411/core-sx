// Implements the `window.spd` API of the original Electron preload on top of Tauri commands / events,
// so the existing React UI runs unchanged. Loaded from index.html before the app bundle.
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { open } from '@tauri-apps/plugin-dialog'
import { unpackDecoded } from './decodeFormat'

const toBytes = (b: ArrayBuffer): Uint8Array | null => (b.byteLength ? new Uint8Array(b) : null)   // empty = "no such file"
// The UI only ever hands file "bytes" to a decoder. With the Rust decoder (every format) we do not ship the file through IPC:
// we return a 1-byte marker that remembers the path; `decodeAny` in the UI then asks Rust to decode it (and reads the real bytes only as a fallback).
const markerPath = new WeakMap<object, string>()
async function marker(filePath: string): Promise<Uint8Array | null> {
  if (!(await invoke<boolean>('sound_exists', { filePath }))) return null
  const m = new Uint8Array(1); markerPath.set(m, filePath); return m
}
function subscribe<T>(name: string, cb: (payload: T) => void): () => void {
  let off: (() => void) | undefined
  let dead = false
  void listen<T>(name, (e) => cb(e.payload)).then((u) => { if (dead) u(); else off = u })
  return () => { dead = true; off?.() }
}

const spd = {
  openProject: () => invoke('project_open'),
  openDevice: () => invoke('project_open_device'),
  exportProject: (project: unknown) => invoke('project_export', { project }),
  createKit: (project: unknown) => invoke('project_create_kit', { project }),
  deleteKit: (project: unknown, slot: number) => invoke('project_delete_kit', { project, slot }),
  addWave: (project: unknown, tagIndex: number) => invoke('wave_add', { project, tagIndex }),
  addWaves: (project: unknown, sources: string[], tagIndex: number) => invoke('wave_add_many', { project, sources, tagIndex }),
  deleteWave: (project: unknown, waveId: number) => invoke('wave_delete', { project, waveId }),
  addTag: (project: unknown, name: string) => invoke('tag_add', { project, name }),
  version: () => invoke<string>('app_version'),
  readWave: (filePath: string) => marker(filePath),
  readWaveRaw: async (filePath: string) => toBytes(await invoke<ArrayBuffer>('wave_read', { filePath })),
  pathOfBytes: (b: Uint8Array) => markerPath.get(b),
  sound: {
    chooseFolder: () => invoke('sound_choose_folder'),
    listFiles: (dirPath: string) => invoke('sound_list_files', { dirPath }),
    scanLibrary: (rootPath: string) => invoke('sound_scan_library', { rootPath }),
    readFile: (filePath: string) => marker(filePath),
    readFileRaw: async (filePath: string) => toBytes(await invoke<ArrayBuffer>('sound_read', { filePath })),
    /** Rust decoder: any supported format → planar f32 (null when the file does not exist) */
    decode: async (filePath: string) => unpackDecoded(await invoke<ArrayBuffer>('sound_decode', { filePath })),
    // the built-in UI sounds ship inside the web bundle (public/sounds/<style>/<file>)
    readBuiltin: async (style: string, fileName: string): Promise<Uint8Array | null> => {
      const safeStyle = style.replace(/[^a-zA-Z0-9_-]/g, '')
      const base = fileName.split('/').pop() || ''
      if (!safeStyle || !base || base !== fileName) return null
      try {
        const r = await fetch(`./sounds/${safeStyle}/${encodeURIComponent(base)}`)
        if (!r.ok || (r.headers.get('content-type') || '').startsWith('text/html')) return null
        const b = new Uint8Array(await r.arrayBuffer())
        return b.byteLength > 0 && b.byteLength <= 8 * 1024 * 1024 ? b : null
      } catch { return null }
    },
  },
  saveWave: (args: { defaultName: string; bytes: Uint8Array }) =>
    invoke('wave_save', args.bytes, { headers: { 'x-default-name': encodeURIComponent(args.defaultName || '') } }),
  writeWave: (args: { filePath: string; bytes: Uint8Array }) =>
    invoke('wave_write', args.bytes, { headers: { 'x-file-path': encodeURIComponent(args.filePath) } }),
  getDeviceStatus: () => invoke('device_status'),
  onDeviceStatus: (listener: (s: any) => void) => subscribe('device:status', listener),
  syncProject: (project: unknown, wavePaths: string[] = []) => invoke('device_sync_project', { project, wavePaths }),
  /** Electron gave `File.path`; Tauri needs the native dialog to get real paths. */
  pickWavFiles: async (): Promise<string[]> => {
    const r = await open({ multiple: true, filters: [{ name: 'WAV Audio', extensions: ['wav', 'wave'] }] })
    return r == null ? [] : Array.isArray(r) ? r : [r]
  },
  pickAudioFile: async (): Promise<{ name: string; path: string; size: number; extension: string } | null> => {
    const r = await open({ multiple: false, filters: [{ name: 'Audio', extensions: ['wav', 'wave', 'aif', 'aiff', 'mp3', 'ogg', 'opus', 'm4a', 'aac', 'flac', 'webm'] }] })
    if (typeof r !== 'string' || !r) return null
    const name = r.split(/[\\/]/).pop() || r
    const extension = (name.split('.').pop() || '').toLowerCase()
    return { name, path: r, size: 0, extension }
  },
  kitTransfer: {
    exportFolder: (kits: unknown[]) => invoke('kit_export_folder', { kits }),
    importFolder: () => invoke('kit_import_folder'),
  },
  setlistTransfer: {
    exportFile: (defaultName: string, content: string) => invoke('setlist_export_file', { defaultName, content }),
    importFile: () => invoke('setlist_import_file'),
  },
  /** Rust audio engine (CoreAudio): any output device, per-pad outputs, monitor output. */
  audio: {
    outputs: () => invoke('audio_outputs'),
    start: (cfg: { deviceId: string; monitorId: string; metronomeDeviceId?: string; routing: string; pairs: number[]; bufferFrames?: number; mono?: boolean }) => invoke('audio_start', cfg),
    stop: () => invoke('audio_stop'),
    routing: (routing: string, pairs: number[]) => invoke('audio_routing', { routing, pairs }),
    mono: (mono: boolean) => invoke('audio_mono', { mono }),
    hit: (pad: number, velocity: number, musicVolume: number, layers: unknown[]) => invoke('audio_hit', { pad, velocity, musicVolume, layers }),
    warm: (pad: number, layers: unknown[]) => invoke('audio_warm', { pad, layers }),
    click: (kind: string, preset: string, pitch: number, volume: number, channel = 'pair:0', monitorOnly = false) => invoke('audio_click', { kind, preset, pitch, volume, channel, monitorOnly }),
    metronomeSet: (cfg: { enabled: boolean; bpm: number; beats: number; noteValue: string; everyBeatAccent: boolean; preset: string; pitch: number; volume: number; channel?: string; monitorOnly?: boolean }) => invoke('audio_metronome_set', cfg),
    metronomePulse: () => invoke('audio_metronome_pulse'),
    stopPad: (pad: number) => invoke('audio_stop_pad', { pad }),
    stopAll: () => invoke('audio_stop_all'),
    testTone: (pad: number) => invoke('audio_test_tone', { pad }),
    preview: (filePath: string, musicVolume: number) => invoke('audio_preview', { filePath, musicVolume }),
    stopPreview: () => invoke('audio_stop_preview'),
    status: () => invoke('audio_status'),
  },
  midi: {
    ports: () => invoke('midi_ports'),
    status: () => invoke('midi_status'),
    openInput: (portIndex: number) => invoke('midi_open_input', { portIndex }),
    openOutput: (portIndex: number) => invoke('midi_open_output', { portIndex }),
    closeInput: () => invoke('midi_close_input'),
    closeOutput: () => invoke('midi_close_output'),
    virtual: (enabled: boolean) => invoke('midi_virtual', { enabled }),
    send: (bytes: number[]) => invoke('midi_send', { bytes }),
    programChange: (channel: number, program: number) => invoke('midi_program_change', { channel, program }),
    note: (channel: number, note: number, velocity = 110) => invoke('midi_note', { channel, note, velocity }),
    identityRequest: (deviceId = 0x10) => invoke('midi_identity_request', { deviceId }),
    onStatus: (listener: (s: any) => void) => subscribe('midi:status', listener),
    onMessage: (listener: (m: any) => void) => subscribe('midi:message', listener),
  },
}
;(window as any).spd = spd

// OS file drops arrive as Tauri events (not HTML5 drop events); forward them as a DOM event the UI can listen to.
void getCurrentWebview().onDragDropEvent((e) => {
  if (e.payload.type === 'drop') window.dispatchEvent(new CustomEvent('spd:files-dropped', { detail: { paths: e.payload.paths } }))
})
