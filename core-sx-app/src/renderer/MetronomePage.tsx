import React, { useEffect, useRef, useState } from 'react'
import { HelpTip } from './UserFeatureViews'
import {
  type MetronomePulse,
  type MetronomeSettings,
  type MetronomeSoundUserPreset,
  type NoteValueId,
  type SetlistPlaylist,
  type SetlistSong,
  buildMetronomeChannelOptions,
  clampBpm,
  clampNum,
  getMetronomePulse,
  normalizeMetronomeChannel,
  stepBpmAtPlace,
  subscribeMetronomePulse,
} from './metronome'

export type PadControlAction = 'audio' | 'metronome_toggle' | 'song_prev' | 'song_next'

export interface MetronomeOutputDeviceOption {
  id: string
  label: string
  channels: number
  channelNames: string[]
  virtual?: boolean
}

function BeatLeds(props: { running: boolean; beats: number; everyBeatAccent: boolean }) {
  const [pulse, setPulse] = useState<MetronomePulse | null>(() => getMetronomePulse())
  useEffect(() => {
    if (!props.running) {
      setPulse(null)
      return
    }
    setPulse(getMetronomePulse())
    return subscribeMetronomePulse(setPulse)
  }, [props.running])

  return (
    <div className="metronome-leds" aria-label="Beat indicators">
      {Array.from({ length: props.beats }, (_, b) => {
        const isNow = props.running && pulse?.beat === b
        const isAccent = isNow && (b === 0 || props.everyBeatAccent) && pulse?.sub === 0
        return (
          <div key={b} className={`metronome-led${isNow ? ' is-now' : ''}${isAccent ? ' is-accent' : ''}`}>
            {b + 1}
          </div>
        )
      })}
    </div>
  )
}

interface MetronomePageProps {
  t: (key: string) => string
  tr: (text: string, ...args: unknown[]) => string
  running: boolean
  onToggle: () => void
  settings: MetronomeSettings
  onChangeSettings: (patch: Partial<MetronomeSettings>) => void
  soundPresets: MetronomeSoundUserPreset[]
  onSaveSoundPreset: (name: string) => void
  onLoadSoundPreset: (preset: MetronomeSoundUserPreset) => void
  onDeleteSoundPreset: (id: string) => void
  setlists: SetlistPlaylist[]
  activeSetlistId: string
  onSelectSetlist: (id: string) => void
  onSaveSetlist: (name: string) => void
  onDeleteSetlist: (id: string) => void
  onExportSetlist: () => void
  onImportSetlist: () => void
  activeSongId: string | null
  onSelectSong: (song: SetlistSong) => void
  onStepSong: (delta: -1 | 1) => void
  onUpdateSong: (songId: string, patch: Partial<SetlistSong>) => void
  onAddSong: () => void
  onDeleteSong: (songId: string) => void
  onMoveSong: (songId: string, dir: -1 | 1) => void
  assignments: Array<{ action?: PadControlAction }>
  onAssignControlPad: (action: 'metronome_toggle' | 'song_prev' | 'song_next', padIndex: number | null) => void
  hasMonitor: boolean
  audioDevices: MetronomeOutputDeviceOption[]
  mainDeviceId: string
  monitorDeviceId: string
  metronomeDeviceId: string
  metronomeChannel: string
  audioError: string
  onChangeMetronomeOutput: (deviceId: string, channel: string) => void
  onTestMetronomeClick: () => void
  onRefreshAudioDevices: () => void
}

const TIME_SIGS: Array<{ label: string; beats: number; unit: 4 | 8 }> = [
  { label: '4/4', beats: 4, unit: 4 },
  { label: '3/4', beats: 3, unit: 4 },
  { label: '2/4', beats: 2, unit: 4 },
  { label: '5/4', beats: 5, unit: 4 },
  { label: '6/8', beats: 6, unit: 8 },
  { label: '7/8', beats: 7, unit: 8 },
]

const NOTE_VALUES: Array<{ id: NoteValueId; label: string; trKey: string }> = [
  { id: '1/4', label: '♩ 1/4', trKey: '四分音符' },
  { id: '1/8', label: '♪ 1/8', trKey: '八分音符' },
  { id: '1/8t', label: '3 連音', trKey: '三連音' },
  { id: '1/16', label: '♬ 1/16', trKey: '十六分音符' },
]

/** Allows typing decimal BPM values AND Logic-Pro-style vertical mouse scrubbing without premature rounding. */
function BpmInput(props: {
  value: number
  onCommit: (bpm: number) => void
  style?: React.CSSProperties
  title?: string
  stopPropagation?: boolean
  inputRef?: React.RefObject<HTMLInputElement | null>
}) {
  const [draft, setDraft] = useState(() => String(props.value))
  const [focused, setFocused] = useState(false)
  const [scrubbing, setScrubbing] = useState(false)
  const skipNextClickFocusRef = useRef(false)

  useEffect(() => {
    if (!focused || scrubbing) setDraft(String(props.value))
  }, [props.value, focused, scrubbing])

  const commitFinal = (rawText: string) => {
    const parsed = Number(rawText.trim())
    if (rawText.trim() !== '' && Number.isFinite(parsed)) {
      const next = clampBpm(parsed)
      props.onCommit(next)
      setDraft(String(next))
    } else {
      setDraft(String(props.value))
    }
  }

  const onPointerDown = (e: React.PointerEvent<HTMLInputElement>) => {
    if (props.stopPropagation) e.stopPropagation()
    if (e.button !== 0) return
    const el = e.currentTarget
    const startY = e.clientY
    const startVal = props.value
    let dragged = false
    const onMove = (ev: PointerEvent) => {
      const dy = startY - ev.clientY
      if (!dragged && Math.abs(dy) < 4) return
      if (!dragged) {
        dragged = true
        skipNextClickFocusRef.current = true
        setScrubbing(true)
        el.blur()
        try {
          el.setPointerCapture(e.pointerId)
        } catch {}
      }
      const stepPerPx = ev.shiftKey ? 0.05 : 0.45
      const rawNext = startVal + dy * stepPerPx
      const next = clampBpm(ev.shiftKey ? Math.round(rawNext * 10) / 10 : Math.round(rawNext))
      setDraft(String(next))
      props.onCommit(next)
    }
    const onUp = () => {
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onUp)
      window.removeEventListener('pointercancel', onUp)
      if (dragged) {
        setScrubbing(false)
        try {
          el.releasePointerCapture(e.pointerId)
        } catch {}
      }
    }
    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onUp)
    window.addEventListener('pointercancel', onUp)
  }

  return (
    <input
      ref={props.inputRef}
      type="number"
      className={`sx-bpm-scrub${scrubbing ? ' is-scrubbing' : ''}`}
      min={30}
      max={300}
      step={0.1}
      style={props.style}
      title={props.title}
      value={draft}
      onPointerDown={onPointerDown}
      onClick={(e) => {
        if (props.stopPropagation) e.stopPropagation()
        if (skipNextClickFocusRef.current) {
          skipNextClickFocusRef.current = false
          e.preventDefault()
          e.currentTarget.blur()
        }
      }}
      onFocus={() => setFocused(true)}
      onChange={(e) => {
        const raw = e.target.value
        setDraft(raw)
        const trimmed = raw.trim()
        if (!trimmed || trimmed.endsWith('.') || /\.\d*0$/.test(trimmed)) return
        const parsed = Number(trimmed)
        if (Number.isFinite(parsed) && parsed >= 30 && parsed <= 300) {
          props.onCommit(clampBpm(parsed))
        }
      }}
      onBlur={(e) => {
        setFocused(false)
        commitFinal(e.target.value)
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter') {
          commitFinal((e.currentTarget as HTMLInputElement).value)
          e.currentTarget.blur()
        }
      }}
    />
  )
}

export function MetronomePage(props: MetronomePageProps) {
  const { settings, tr } = props
  const [soundName, setSoundName] = useState('')
  const [setlistName, setSetlistName] = useState('')
  const [activeDigitPlace, setActiveDigitPlace] = useState<number | null>(null)
  const bpmInputRef = useRef<HTMLInputElement | null>(null)
  const tapTimesRef = useRef<number[]>([])

  const startDigitScrub = (e: React.PointerEvent<HTMLElement>, placeStep: number) => {
    if (e.button !== 0) return
    e.preventDefault()
    e.stopPropagation()
    const el = e.currentTarget
    try {
      el.setPointerCapture(e.pointerId)
    } catch {}
    const startY = e.clientY
    const startVal = settings.bpm
    const pxPerStep = placeStep >= 100 ? 18 : 10
    setActiveDigitPlace(placeStep)
    const onMove = (ev: PointerEvent) => {
      const steps = Math.round((startY - ev.clientY) / pxPerStep)
      props.onChangeSettings({ bpm: stepBpmAtPlace(startVal, placeStep, steps) })
    }
    const onUp = () => {
      setActiveDigitPlace(null)
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onUp)
      window.removeEventListener('pointercancel', onUp)
      try {
        el.releasePointerCapture(e.pointerId)
      } catch {}
    }
    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onUp)
    window.addEventListener('pointercancel', onUp)
  }

  const activeSetlist = props.setlists.find((s) => s.id === props.activeSetlistId) || props.setlists[0]
  const songs = activeSetlist?.songs || []
  const currentSongIndex = props.activeSongId ? songs.findIndex((s) => s.id === props.activeSongId) : -1
  const currentSong = currentSongIndex >= 0 ? songs[currentSongIndex] : null

  const findActionPad = (action: 'metronome_toggle' | 'song_prev' | 'song_next'): string => {
    const idx = props.assignments.findIndex((a) => a.action === action)
    return idx >= 0 ? String(idx) : ''
  }

  const handleTap = () => {
    const now = performance.now()
    const recent = tapTimesRef.current.filter((t) => now - t < 2000)
    recent.push(now)
    tapTimesRef.current = recent.slice(-5)
    if (recent.length >= 2) {
      let sum = 0
      for (let i = 1; i < recent.length; i++) sum += recent[i] - recent[i - 1]
      const avgMs = sum / (recent.length - 1)
      if (avgMs > 180) {
        props.onChangeSettings({ bpm: clampBpm(Math.round((60000 / avgMs) * 10) / 10) })
      }
    }
  }

  const padOptions = Array.from({ length: 10 }, (_, i) => ({
    value: String(i),
    label: i === 9 ? 'KICK' : `PAD ${i + 1}`,
  }))

  const mainDev = props.audioDevices.find((d) => d.id === props.mainDeviceId) || props.audioDevices[0]
  const monitorDev = props.monitorDeviceId ? props.audioDevices.find((d) => d.id === props.monitorDeviceId) : undefined
  const targetDev =
    props.metronomeDeviceId === 'monitor'
      ? (monitorDev || mainDev)
      : props.metronomeDeviceId
        ? (props.audioDevices.find((d) => d.id === props.metronomeDeviceId) || mainDev)
        : mainDev
  const targetChannels = targetDev?.channels || 2
  const targetChannelNames = targetDev?.channelNames || []
  const channelOpts = buildMetronomeChannelOptions(targetChannels, targetChannelNames)
  const effectiveChannel = normalizeMetronomeChannel(props.metronomeChannel, targetChannels)
  const deviceValue =
    props.metronomeDeviceId === 'monitor'
      ? (props.hasMonitor ? 'monitor' : '')
      : props.audioDevices.some((d) => d.id === props.metronomeDeviceId)
        ? props.metronomeDeviceId
        : ''
  const detectedSummary = targetChannelNames.length
    ? targetChannelNames.slice(0, 6).join(' · ') + (targetChannelNames.length > 6 ? ` … (${targetChannels} ch)` : '')
    : `${targetChannels} ch`

  return (
    <main className="metronome-page">
      <div className="metronome-col">
        <section className="metronome-card">
          <div className="metronome-card-head">
            <div className="sx-label-with-help">
              <div>
                <div className="eyebrow">METRONOME · TAMA RW200</div>
                <strong>{tr('節拍器')}</strong>
              </div>
              <HelpTip
                tr={tr}
                title={tr('節拍器與重音說明')}
                lines={[
                  tr('預設提供參考 TAMA RW200 的電子音（Sound 1）與木魚／鼓棒音（Sound 2），可微調音高並儲存個人聲音預設。'),
                  tr('開啟「每拍正拍都重音」時，小節內每一拍的正拍皆會以重音聲響輸出；關閉時僅第一拍為重音。'),
                ]}
              />
            </div>
            <div className="metronome-row-inline">
              <button type="button" className="btn mini" onClick={handleTap}>
                TAP
              </button>
              <button
                type="button"
                className={`btn ${props.running ? 'primary' : 'secondary'}`}
                onClick={props.onToggle}
              >
                {props.running ? `■ ${tr('停止節拍器')}` : `▶ ${tr('開始節拍器')}`}
              </button>
            </div>
          </div>

          <div className="metronome-current-track" aria-label={tr('目前歌曲')}>
            <span className="metronome-track-tag">{tr('目前歌曲')}</span>
            <strong className="metronome-track-title">
              {currentSong ? currentSong.title : tr('未選擇曲目（自由節拍）')}
            </strong>
            {currentSong && (
              <span className="metronome-track-meta">
                {activeSetlist?.name ? `${activeSetlist.name} · ` : ''}
                {currentSongIndex + 1}/{songs.length}
              </span>
            )}
            <div className="metronome-row-inline">
              <button
                type="button"
                className="btn mini"
                disabled={!songs.length}
                title={tr('上一首')}
                onClick={() => props.onStepSong(-1)}
              >
                ⏮
              </button>
              <button
                type="button"
                className="btn mini"
                disabled={!songs.length}
                title={tr('下一首')}
                onClick={() => props.onStepSong(1)}
              >
                ⏭
              </button>
            </div>
          </div>

          <BeatLeds running={props.running} beats={settings.beats} everyBeatAccent={settings.everyBeatAccent} />

          <div className="metronome-bpm-bar">
            {(() => {
              const [intStr, decStr] = settings.bpm.toFixed(2).split('.')
              const digits: Array<{ ch: string; place: number; label: string; isFrac?: boolean }> = []
              if (intStr.length >= 3) digits.push({ ch: intStr[0], place: 100, label: tr('百位 ±100') })
              digits.push({ ch: intStr[intStr.length - 2] ?? '0', place: 10, label: tr('十位 ±10') })
              digits.push({ ch: intStr[intStr.length - 1] ?? '0', place: 1, label: tr('個位 ±1') })
              const fracDigits: Array<{ ch: string; place: number; label: string }> = [
                { ch: decStr[0] ?? '0', place: 0.1, label: tr('十分位 ±0.1') },
                { ch: decStr[1] ?? '0', place: 0.01, label: tr('百分位 ±0.01') },
              ]
              const renderDigit = (d: { ch: string; place: number; label: string }, isFrac = false) => (
                <span
                  key={d.place}
                  role="slider"
                  tabIndex={0}
                  aria-label={`BPM ${d.label}`}
                  aria-valuemin={30}
                  aria-valuemax={300}
                  aria-valuenow={settings.bpm}
                  title={`${d.label} · ${tr('上下拖曳自動進退位，雙擊直接輸入')}`}
                  className={`sx-bpm-digit${isFrac ? ' is-frac' : ''}${activeDigitPlace === d.place ? ' is-scrubbing' : ''}`}
                  onPointerDown={(e) => startDigitScrub(e, d.place)}
                  onKeyDown={(e) => {
                    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
                      e.preventDefault()
                      props.onChangeSettings({ bpm: stepBpmAtPlace(settings.bpm, d.place, e.key === 'ArrowUp' ? 1 : -1) })
                    }
                  }}
                >
                  {d.ch}
                </span>
              )
              return (
                <div
                  className={`metronome-bpm-readout sx-bpm-digits${activeDigitPlace !== null ? ' is-scrubbing' : ''}`}
                  title={tr('游標指到哪一位數即調整該位數（上下拖曳自動進位/退位）· 雙擊直接輸入')}
                  onPointerDown={(e) => startDigitScrub(e, 1)}
                  onDoubleClick={() => {
                    bpmInputRef.current?.focus()
                    bpmInputRef.current?.select()
                  }}
                >
                  {digits.map((d) => renderDigit(d, false))}
                  <span className="sx-bpm-dot" aria-hidden="true">.</span>
                  {fracDigits.map((d) => renderDigit(d, true))}
                  <small>BPM</small>
                </div>
              )
            })()}
            <button
              type="button"
              className="btn mini"
              onClick={() => props.onChangeSettings({ bpm: clampBpm(settings.bpm - 1) })}
            >
              -1
            </button>
            <button
              type="button"
              className="btn mini"
              onClick={() => props.onChangeSettings({ bpm: clampBpm(settings.bpm - 0.1) })}
            >
              -0.1
            </button>
            <input
              type="range"
              style={{ flex: '1 1 140px', minWidth: 120 }}
              min={30}
              max={300}
              step={0.1}
              data-default="120"
              value={settings.bpm}
              onChange={(e) => props.onChangeSettings({ bpm: clampBpm(Number(e.target.value)) })}
            />
            <button
              type="button"
              className="btn mini"
              onClick={() => props.onChangeSettings({ bpm: clampBpm(settings.bpm + 0.1) })}
            >
              +0.1
            </button>
            <button
              type="button"
              className="btn mini"
              onClick={() => props.onChangeSettings({ bpm: clampBpm(settings.bpm + 1) })}
            >
              +1
            </button>
            <BpmInput
              inputRef={bpmInputRef}
              value={settings.bpm}
              style={{ width: 80 }}
              title={tr('點選輸入數值，或按住滑鼠上下拖曳調整拍速')}
              onCommit={(bpm) => props.onChangeSettings({ bpm })}
            />
          </div>

          <div className="metronome-controls-grid">
            <div className="metronome-field">
              <span>{tr('拍號')}</span>
              <div className="metronome-row-inline">
                {TIME_SIGS.map((ts) => (
                  <button
                    key={ts.label}
                    type="button"
                    className={`btn mini ${settings.beats === ts.beats && settings.unit === ts.unit ? 'primary' : ''}`}
                    onClick={() => props.onChangeSettings({ beats: ts.beats, unit: ts.unit })}
                  >
                    {ts.label}
                  </button>
                ))}
              </div>
              <div className="metronome-row-inline">
                <input
                  type="number"
                  min={1}
                  max={16}
                  style={{ width: 54 }}
                  value={settings.beats}
                  onChange={(e) => props.onChangeSettings({ beats: clampNum(Number(e.target.value) || 4, 1, 16) })}
                />
                <span>/</span>
                <select
                  value={settings.unit}
                  onChange={(e) => props.onChangeSettings({ unit: Number(e.target.value) === 8 ? 8 : 4 })}
                >
                  <option value={4}>4</option>
                  <option value={8}>8</option>
                </select>
              </div>
            </div>

            <div className="metronome-field">
              <span>{tr('音符時值')}</span>
              <div className="metronome-row-inline">
                {NOTE_VALUES.map((nv) => (
                  <button
                    key={nv.id}
                    type="button"
                    className={`btn mini ${settings.noteValue === nv.id ? 'primary' : ''}`}
                    title={tr(nv.trKey)}
                    onClick={() => props.onChangeSettings({ noteValue: nv.id })}
                  >
                    {nv.label}
                  </button>
                ))}
              </div>
              <label className="midi-app-toggle" style={{ marginTop: 4 }}>
                <input
                  type="checkbox"
                  checked={settings.everyBeatAccent}
                  onChange={(e) => props.onChangeSettings({ everyBeatAccent: e.target.checked })}
                />
                <span>{tr('每拍正拍都重音')}</span>
              </label>
            </div>
          </div>
        </section>

        <section className="metronome-card">
          <div className="metronome-card-head">
            <div>
              <div className="eyebrow">RW200 SOUND ENGINE</div>
              <strong>{tr('節拍器音色與個人聲音設定')}</strong>
            </div>
          </div>

          <div className="sx-seg is-opt" role="tablist">
            <button
              type="button"
              role="tab"
              aria-selected={settings.soundPreset === 'rw200_1'}
              className={settings.soundPreset === 'rw200_1' ? 'on' : ''}
              onClick={() => props.onChangeSettings({ soundPreset: 'rw200_1' })}
            >
              RW200 · Sound 1 ({tr('電子音')})
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={settings.soundPreset === 'rw200_2'}
              className={settings.soundPreset === 'rw200_2' ? 'on' : ''}
              onClick={() => props.onChangeSettings({ soundPreset: 'rw200_2' })}
            >
              RW200 · Sound 2 ({tr('木魚/鼓棒')})
            </button>
          </div>

          <div className="metronome-controls-grid">
            <label className="settings-row">
              <span>
                {tr('節拍器音高')} <b>{settings.pitch > 0 ? `+${settings.pitch}` : settings.pitch} st</b>
              </span>
              <input
                type="range"
                min={-12}
                max={12}
                step={0.5}
                data-default="0"
                value={settings.pitch}
                onChange={(e) => props.onChangeSettings({ pitch: Number(e.target.value) })}
              />
            </label>
            <label className="settings-row">
              <span>
                {tr('節拍器音量')} <b>{settings.volume}</b>
              </span>
              <input
                type="range"
                min={0}
                max={100}
                data-default="85"
                value={settings.volume}
                onChange={(e) => props.onChangeSettings({ volume: Number(e.target.value) })}
              />
            </label>
          </div>

          <div className="metronome-preset-chips">
            {props.soundPresets.map((p) => (
              <span
                key={p.id}
                className={`metronome-preset-chip ${
                  settings.soundPreset === p.soundPreset && settings.pitch === p.pitch ? 'active' : ''
                }`}
              >
                <button type="button" onClick={() => props.onLoadSoundPreset(p)}>
                  {p.name} ({p.soundPreset === 'rw200_1' ? 'S1' : 'S2'} · {p.pitch >= 0 ? `+${p.pitch}` : p.pitch}st)
                </button>
                <button type="button" onClick={() => props.onDeleteSoundPreset(p.id)} aria-label={tr('刪除')}>
                  ×
                </button>
              </span>
            ))}
          </div>
        </section>

        <section className="metronome-card">
          <div className="metronome-card-head">
            <div className="sx-label-with-help">
              <div>
                <div className="eyebrow">METRONOME OUTPUT</div>
                <strong>{tr('節拍器獨立輸出')}</strong>
              </div>
              <HelpTip
                tr={tr}
                title={tr('節拍器獨立輸出控台說明')}
                lines={[
                  tr('可自動偵測錄音介面（如 Focusrite Scarlett 6i6）的所有輸出聲道對與單聲道，將純節拍器單獨送往控台或鼓手監聽。'),
                  tr('主輸出若只走 1–2（如 Mon 1 / Mon 2），將節拍器指定到 3–4（Line 3 / Line 4）或單聲道 Ch 3 即可完全隔離 PAD 聲音。'),
                  tr('也可獨立指定至另一台裝置（例如 Mac 耳機孔／喇叭），不帶任何 PAD 取樣聲。'),
                ]}
              />
            </div>
            <div className="metronome-row-inline">
              <button type="button" className="btn mini" onClick={props.onRefreshAudioDevices}>
                ↻ {tr('重新偵測')}
              </button>
              <button type="button" className="btn mini primary" onClick={props.onTestMetronomeClick}>
                ♪ {tr('測試節拍聲')}
              </button>
            </div>
          </div>

          <div className="metronome-controls-grid">
            <label className="metronome-field">
              <span>{tr('節拍器輸出裝置')}</span>
              <select
                value={deviceValue}
                onChange={(e) => {
                  const nextDevId = e.target.value
                  const nextTarget =
                    nextDevId === 'monitor'
                      ? monitorDev
                      : nextDevId
                        ? props.audioDevices.find((d) => d.id === nextDevId)
                        : mainDev
                  const nextCh = normalizeMetronomeChannel(props.metronomeChannel, nextTarget?.channels || 2)
                  props.onChangeMetronomeOutput(nextDevId, nextCh)
                }}
              >
                <option value="">
                  {tr('跟隨主輸出')}（{mainDev?.label || tr('系統預設輸出')}）
                </option>
                {props.hasMonitor && monitorDev && (
                  <option value="monitor">
                    {tr('僅輸出至監聽裝置')}（{monitorDev.label}）
                  </option>
                )}
                {props.audioDevices.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.label}{d.virtual ? ` · ${tr('虛擬裝置')}` : ''}
                  </option>
                ))}
              </select>
            </label>

            <label className="metronome-field">
              <span>{tr('節拍器輸出聲道')}</span>
              <select
                value={effectiveChannel}
                onChange={(e) => props.onChangeMetronomeOutput(deviceValue, e.target.value)}
              >
                {channelOpts.pairs.length > 0 && (
                  <optgroup label={tr('立體聲輸出對 (Stereo Pair)')}>
                    {channelOpts.pairs.map((opt) => (
                      <option key={opt.value} value={opt.value}>
                        {opt.label}
                      </option>
                    ))}
                  </optgroup>
                )}
                <optgroup label={tr('單聲道獨立輸出 (Mono Out)')}>
                  {channelOpts.monos.map((opt) => (
                    <option key={opt.value} value={opt.value}>
                      {opt.label}
                    </option>
                  ))}
                </optgroup>
              </select>
            </label>
          </div>

          <div className={`metronome-output-status${props.audioError ? ' is-err' : ''}`}>
            {props.audioError || `${tr('已偵測輸出')}：${detectedSummary}`}
          </div>
        </section>
      </div>

      <div className="metronome-col metronome-col-setlist">
        <section className="metronome-card">
          <div className="metronome-card-head">
            <div className="sx-label-with-help">
              <div>
                <div className="eyebrow">PAD TRIGGER MAPPING</div>
                <strong>{tr('指定 PAD 控制')}</strong>
              </div>
              <HelpTip
                tr={tr}
                title={tr('PAD 快捷控制')}
                lines={[tr('可指定任一 PAD（含實體 SPD-SX MIDI 敲擊）用來開關節拍器，或切換歌單的上一首／下一首。')]}
              />
            </div>
          </div>

          <div className="metronome-pad-grid">
            <label className="metronome-field">
              <span>{tr('節拍器開關 PAD')}</span>
              <select
                value={findActionPad('metronome_toggle')}
                onChange={(e) =>
                  props.onAssignControlPad('metronome_toggle', e.target.value === '' ? null : Number(e.target.value))
                }
              >
                <option value="">{tr('未指定')}</option>
                {padOptions.map((o) => (
                  <option key={o.value} value={o.value}>
                    {o.label}
                  </option>
                ))}
              </select>
            </label>
            <label className="metronome-field">
              <span>{tr('上一首 PAD')}</span>
              <select
                value={findActionPad('song_prev')}
                onChange={(e) =>
                  props.onAssignControlPad('song_prev', e.target.value === '' ? null : Number(e.target.value))
                }
              >
                <option value="">{tr('未指定')}</option>
                {padOptions.map((o) => (
                  <option key={o.value} value={o.value}>
                    {o.label}
                  </option>
                ))}
              </select>
            </label>
            <label className="metronome-field">
              <span>{tr('下一首 PAD')}</span>
              <select
                value={findActionPad('song_next')}
                onChange={(e) =>
                  props.onAssignControlPad('song_next', e.target.value === '' ? null : Number(e.target.value))
                }
              >
                <option value="">{tr('未指定')}</option>
                {padOptions.map((o) => (
                  <option key={o.value} value={o.value}>
                    {o.label}
                  </option>
                ))}
              </select>
            </label>
          </div>
        </section>

        <section className="metronome-card setlist-card">
          <div className="metronome-card-head">
            <div>
              <div className="eyebrow">SETLIST</div>
              <strong>{tr('歌單管理')}</strong>
            </div>
            <div className="metronome-row-inline">
              <select value={activeSetlist?.id || ''} onChange={(e) => props.onSelectSetlist(e.target.value)}>
                {props.setlists.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name} ({s.songs.length})
                  </option>
                ))}
              </select>
              <button type="button" className="btn mini" onClick={props.onExportSetlist}>
                {tr('匯出歌單')}
              </button>
              <button type="button" className="btn mini" onClick={props.onImportSetlist}>
                {tr('匯入歌單')}
              </button>
              {props.setlists.length > 1 && activeSetlist && (
                <button
                  type="button"
                  className="btn mini"
                  onClick={() => props.onDeleteSetlist(activeSetlist.id)}
                >
                  {tr('刪除')}
                </button>
              )}
            </div>
          </div>

          <div className="theme-user-save">
            <input
              className="search"
              value={setlistName}
              onChange={(e) => setSetlistName(e.target.value)}
              placeholder={tr('輸入新歌單名稱並儲存…')}
            />
            <button
              type="button"
              className="btn mini"
              disabled={!setlistName.trim()}
              onClick={() => {
                props.onSaveSetlist(setlistName.trim())
                setSetlistName('')
              }}
            >
              {tr('儲存歌單')}
            </button>
            <button type="button" className="btn mini primary" onClick={props.onAddSong}>
              ＋ {tr('新增歌曲')}
            </button>
          </div>

          <div className="setlist-now-bar">
            <button type="button" className="btn mini" disabled={!songs.length} onClick={() => props.onStepSong(-1)}>
              ⏮ {tr('上一首')}
            </button>
            <div className="setlist-now-meta">
              <strong>{currentSong ? currentSong.title : tr('未選擇歌單歌曲')}</strong>
              <small>
                {currentSong
                  ? `${currentSong.bpm} BPM · ${currentSong.beats}/${currentSong.unit} · ${currentSong.noteValue} · ${
                      currentSong.everyBeatAccent ? tr('每拍正拍重音') : tr('首拍重音')
                    }`
                  : tr('點選下方歌曲即可套用拍速與時值')}
              </small>
            </div>
            <button type="button" className="btn mini" disabled={!songs.length} onClick={() => props.onStepSong(1)}>
              {tr('下一首')} ⏭
            </button>
          </div>

          <div className="setlist-song-list" data-scroll-ok>
            {songs.length === 0 ? (
              <div className="midi-empty">{tr('此歌單尚無歌曲')}</div>
            ) : (
              songs.map((song) => {
                const isActive = song.id === props.activeSongId
                return (
                  <div
                    key={song.id}
                    className={`setlist-song-row ${isActive ? 'active' : ''}`}
                    onClick={() => props.onSelectSong(song)}
                  >
                    <input
                      value={song.title}
                      onClick={(e) => e.stopPropagation()}
                      onChange={(e) => props.onUpdateSong(song.id, { title: e.target.value })}
                      title={tr('歌名')}
                    />
                    <select
                      value={`${song.beats}/${song.unit}`}
                      onClick={(e) => e.stopPropagation()}
                      onChange={(e) => {
                        const [b, u] = e.target.value.split('/').map(Number)
                        props.onUpdateSong(song.id, { beats: b || 4, unit: u === 8 ? 8 : 4 })
                      }}
                      title={tr('拍號')}
                    >
                      {TIME_SIGS.map((ts) => (
                        <option key={ts.label} value={ts.label}>
                          {ts.label}
                        </option>
                      ))}
                    </select>
                    <BpmInput
                      value={song.bpm}
                      stopPropagation
                      title="BPM"
                      onCommit={(bpm) => props.onUpdateSong(song.id, { bpm })}
                    />
                    <select
                      value={song.noteValue}
                      onClick={(e) => e.stopPropagation()}
                      onChange={(e) => props.onUpdateSong(song.id, { noteValue: e.target.value as NoteValueId })}
                      title={tr('音符時值')}
                    >
                      {NOTE_VALUES.map((nv) => (
                        <option key={nv.id} value={nv.id}>
                          {nv.id}
                        </option>
                      ))}
                    </select>
                    <button
                      type="button"
                      className={`btn mini ${song.everyBeatAccent ? 'primary' : ''}`}
                      title={tr('是否每拍正拍都重音')}
                      onClick={(e) => {
                        e.stopPropagation()
                        props.onUpdateSong(song.id, { everyBeatAccent: !song.everyBeatAccent })
                      }}
                    >
                      {song.everyBeatAccent ? tr('每拍重') : tr('首拍重')}
                    </button>
                    <div className="metronome-row-inline" onClick={(e) => e.stopPropagation()}>
                      <button type="button" className="btn mini" onClick={() => props.onMoveSong(song.id, -1)}>
                        ↑
                      </button>
                      <button type="button" className="btn mini" onClick={() => props.onMoveSong(song.id, 1)}>
                        ↓
                      </button>
                      <button type="button" className="btn mini" onClick={() => props.onDeleteSong(song.id)}>
                        ×
                      </button>
                    </div>
                  </div>
                )
              })
            )}
          </div>
        </section>
      </div>
    </main>
  )
}
