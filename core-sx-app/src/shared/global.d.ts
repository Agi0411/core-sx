import type { ProjectModel, DeviceStatus } from './models'

declare global {
  interface Window {
    spd: {
      openProject: () => Promise<ProjectModel | null>
      openDevice: () => Promise<ProjectModel>
      exportProject: (project: ProjectModel) => Promise<{ canceled: boolean; path?: string }>
      createKit: (project: ProjectModel) => Promise<import('./models').KitModel>
      deleteKit: (project: ProjectModel, slot: number) => Promise<ProjectModel>
      addWave: (project: ProjectModel, tagIndex: number) => Promise<ProjectModel | null>
      addWaves: (project: ProjectModel, sources: string[], tagIndex: number) => Promise<ProjectModel>
      deleteWave: (project: ProjectModel, waveId: number) => Promise<ProjectModel>
      addTag: (project: ProjectModel, name: string) => Promise<ProjectModel>
      version: () => Promise<string>
      readWave: (filePath: string) => Promise<Uint8Array | null>
      readWaveRaw: (filePath: string) => Promise<Uint8Array | null>
      pathOfBytes: (bytes: Uint8Array) => string | undefined
      sound: {
        chooseFolder: () => Promise<string | null>
        listFiles: (dirPath: string) => Promise<Array<{ name: string; path: string; size: number; extension: string }>>
        scanLibrary: (rootPath: string) => Promise<{ rootPath: string; supportedExtensions: string[]; groups: Array<{ name: string; path: string; files: Array<{ name: string; path: string; size: number; extension: string }> }> }>
        readFile: (filePath: string) => Promise<Uint8Array | null>
        readFileRaw: (filePath: string) => Promise<Uint8Array | null>
        decode: (filePath: string) => Promise<{ channels: Float32Array[]; sampleRate: number; length: number } | null>
        readBuiltin: (style: string, fileName: string) => Promise<Uint8Array | null>
      }
      saveWave: (args: { defaultName: string; bytes: Uint8Array }) => Promise<{ canceled: boolean; path?: string }>;
      writeWave: (args: { filePath: string; bytes: Uint8Array }) => Promise<{ written: boolean; path: string }>;
      getDeviceStatus: () => Promise<DeviceStatus>;
      onDeviceStatus: (listener: (status: DeviceStatus) => void) => () => void;
      syncProject: (project: ProjectModel, wavePaths?: string[]) => Promise<{ synced: boolean; path?: string; kitsSynced: number; wavesSynced: number; warning?: string }>
      /** Tauri only: native multi-file picker for .wav files (replaces `<input type=file>` + `File.path`) */
      pickWavFiles: () => Promise<string[]>
      pickAudioFile: () => Promise<{ name: string; path: string; size: number; extension: string } | null>
      kitTransfer: {
        exportFolder: (kits: unknown[]) => Promise<{ canceled: boolean; path?: string; count?: number }>
        importFolder: () => Promise<{ canceled: boolean; path?: string; files?: Array<{ name: string; content: string }> }>
      }
      setlistTransfer?: {
        exportFile: (defaultName: string, content: string) => Promise<{ canceled: boolean; path?: string }>
        importFile: () => Promise<{ canceled: boolean; path?: string; name?: string; content?: string }>
      }
      audio?: {
        outputs: () => Promise<Array<{ id: string; name: string; channels: number; sampleRate: number; isDefault: boolean; channelNames?: string[] }>>
        start: (cfg: { deviceId: string; monitorId: string; metronomeDeviceId?: string; routing: string; pairs: number[]; bufferFrames?: number; mono?: boolean }) => Promise<{ channels: number; sampleRate: number; bufferFrames?: number | null; monitor: boolean; metronomeChannels?: number; dedicatedMetronome?: boolean }>
        stop: () => Promise<void>
        routing: (routing: string, pairs: number[]) => Promise<void>
        mono: (mono: boolean) => Promise<void>
        hit: (pad: number, velocity: number, musicVolume: number, layers: unknown[]) => Promise<void>
        warm: (pad: number, layers: unknown[]) => Promise<void>
        click: (kind: string, preset: string, pitch: number, volume: number, channel?: string, monitorOnly?: boolean) => Promise<void>
        metronomeSet: (cfg: { enabled: boolean; bpm: number; beats: number; noteValue: string; everyBeatAccent: boolean; preset: string; pitch: number; volume: number; channel?: string; monitorOnly?: boolean }) => Promise<void>
        metronomePulse: () => Promise<{ seq: number; beat: number; sub: number; kind: 'accent' | 'beat' | 'sub' }>
        stopPad: (pad: number) => Promise<void>
        stopAll: () => Promise<void>
        testTone: (pad: number) => Promise<void>
        preview: (filePath: string, musicVolume: number) => Promise<void>
        stopPreview: () => Promise<void>
        status: () => Promise<{ running: boolean; channels?: number; sampleRate?: number; bufferFrames?: number | null; voices?: number }>
      }
      midi: {
        ports: () => Promise<import('./midi-types').MidiPorts>
        status: () => Promise<import('./midi-types').MidiStatus>
        openInput: (portIndex: number) => Promise<import('./midi-types').MidiPortInfo>
        openOutput: (portIndex: number) => Promise<import('./midi-types').MidiPortInfo>
        closeInput: () => Promise<import('./midi-types').MidiStatus>
        closeOutput: () => Promise<import('./midi-types').MidiStatus>
        virtual: (enabled: boolean) => Promise<import('./midi-types').MidiStatus>
        send: (bytes: number[]) => Promise<number[]>
        programChange: (channel: number, program: number) => Promise<number[]>
        note: (channel: number, note: number, velocity?: number) => Promise<void>
        identityRequest: (deviceId?: number) => Promise<number[]>
        onStatus: (listener: (status: import('./midi-types').MidiStatus) => void) => () => void
        onMessage: (listener: (message: import('./midi-types').MidiMessageLog) => void) => () => void
      }
    }
  }
}

export {}
