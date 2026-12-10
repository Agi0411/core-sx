import test from 'node:test'
import assert from 'node:assert/strict'
import {
  buildMetronomeChannelOptions,
  clampBpm,
  classifyMetronomeStep,
  formatChannelPairLabel,
  mergeImportedSetlists,
  normalizeMetronomeChannel,
  normalizeMetronomeSettings,
  normalizeSetlistSong,
  parseImportedSetlists,
  serializeSetlistExport,
  stepBpmAtPlace,
  stepIntervalSeconds,
  stepSetlistSong,
  subdivisionsForNoteValue,
} from '../src/renderer/metronome'

test('subdivisionsForNoteValue and stepIntervalSeconds compute exact timing', () => {
  assert.equal(subdivisionsForNoteValue('1/4'), 1)
  assert.equal(subdivisionsForNoteValue('1/8'), 2)
  assert.equal(subdivisionsForNoteValue('1/8t'), 3)
  assert.equal(subdivisionsForNoteValue('1/16'), 4)

  assert.equal(stepIntervalSeconds(120, '1/4'), 0.5)
  assert.equal(stepIntervalSeconds(120, '1/8'), 0.25)
  assert.equal(stepIntervalSeconds(120, '1/16'), 0.125)
})

test('classifyMetronomeStep honors everyBeatAccent toggle', () => {
  assert.equal(classifyMetronomeStep(0, 0, false), 'accent')
  assert.equal(classifyMetronomeStep(1, 0, false), 'beat')
  assert.equal(classifyMetronomeStep(1, 1, false), 'sub')

  assert.equal(classifyMetronomeStep(0, 0, true), 'accent')
  assert.equal(classifyMetronomeStep(2, 0, true), 'accent')
  assert.equal(classifyMetronomeStep(2, 1, true), 'sub')
})

test('stepSetlistSong navigates forward and backward cleanly', () => {
  const songs = [
    normalizeSetlistSong({ id: 'a', title: 'Intro', bpm: 95, noteValue: '1/4', everyBeatAccent: false }, 0),
    normalizeSetlistSong({ id: 'b', title: 'Verse', bpm: 128, noteValue: '1/8', everyBeatAccent: true }, 1),
    normalizeSetlistSong({ id: 'c', title: 'Chorus', bpm: 140, noteValue: '1/16', everyBeatAccent: true }, 2),
  ]
  assert.equal(stepSetlistSong(songs, 'a', 1)?.id, 'b')
  assert.equal(stepSetlistSong(songs, 'c', 1)?.id, 'a')
  assert.equal(stepSetlistSong(songs, 'a', -1)?.id, 'c')
  assert.equal(stepSetlistSong(songs, null, 1)?.id, 'a')
  assert.equal(stepSetlistSong([], null, 1), null)
})

test('normalizeMetronomeSettings clamps pitch, volume, beats and bpm', () => {
  const s = normalizeMetronomeSettings({ bpm: 999, beats: 0, unit: 8, noteValue: '1/8t', pitch: -40, volume: 150, soundPreset: 'rw200_2', everyBeatAccent: true })
  assert.equal(s.bpm, 300)
  assert.equal(s.beats, 1)
  assert.equal(s.unit, 8)
  assert.equal(s.noteValue, '1/8t')
  assert.equal(s.pitch, -12)
  assert.equal(s.volume, 100)
  assert.equal(s.soundPreset, 'rw200_2')
  assert.equal(s.everyBeatAccent, true)
})

test('buildMetronomeChannelOptions surfaces Scarlett 6i6 hardware channel names and mono outs', () => {
  const scarlettNames = [
    'Mon 1', 'Mon 2', 'Line 3', 'Line 4',
    'S/PDIF L', 'S/PDIF R', 'DAW 7', 'DAW 8',
    'DAW 9', 'DAW 10', 'DAW 11', 'DAW 12',
  ]
  const opts = buildMetronomeChannelOptions(12, scarlettNames)
  assert.equal(opts.pairs.length, 6)
  assert.equal(opts.pairs[0].value, 'pair:0')
  assert.equal(opts.pairs[0].label, '1–2 · Mon 1 / Mon 2')
  assert.equal(opts.pairs[1].value, 'pair:1')
  assert.equal(opts.pairs[1].label, '3–4 · Line 3 / Line 4')
  assert.equal(opts.pairs[2].label, '5–6 · S/PDIF L / S/PDIF R')
  assert.equal(opts.monos.length, 12)
  assert.equal(opts.monos[2].value, 'mono:2')
  assert.equal(opts.monos[2].label, 'Ch 3 · Line 3')

  assert.equal(formatChannelPairLabel(1, ['Out 1', 'Out 2', 'Out 3', 'Out 4']), '3–4')
  assert.equal(normalizeMetronomeChannel('pair:4', 2), 'pair:0')
  assert.equal(normalizeMetronomeChannel('mono:2', 12), 'mono:2')
  assert.equal(normalizeMetronomeChannel('mono:10', 4), 'pair:0')
})

test('decimal BPM is preserved up to two decimal places across settings, setlist songs, and timing', () => {
  assert.equal(clampBpm(120.5), 120.5)
  assert.equal(clampBpm(120.1 + 0.2), 120.3)
  assert.equal(clampBpm(98.765), 98.77)
  assert.equal(clampBpm(10), 30)
  assert.equal(clampBpm(500), 300)

  const settings = normalizeMetronomeSettings({ bpm: 128.75 })
  assert.equal(settings.bpm, 128.75)

  const song = normalizeSetlistSong({ id: 'dec', title: 'Decimal Track', bpm: 96.4 }, 0)
  assert.equal(song.bpm, 96.4)

  assert.ok(Math.abs(stepIntervalSeconds(120.5, '1/4') - 60 / 120.5) < 1e-9)
})

test('setlist export and import round-trip decimal BPMs and deduplicate colliding ids', () => {
  const existing = [
    {
      id: 'set-1',
      name: 'Main Show',
      updatedAt: '2026-11-29T00:00:00.000Z',
      songs: [
        normalizeSetlistSong({ id: 's1', title: 'Opener', bpm: 124.5, beats: 4, unit: 4, noteValue: '1/8', everyBeatAccent: true }, 0),
      ],
    },
  ]
  const raw = serializeSetlistExport(existing)
  let seq = 0
  const parsed = parseImportedSetlists(raw, () => `imp-${++seq}`)
  assert.equal(parsed.length, 1)
  assert.equal(parsed[0].name, 'Main Show')
  assert.equal(parsed[0].songs[0].bpm, 124.5)
  assert.equal(parsed[0].songs[0].everyBeatAccent, true)

  const merged = mergeImportedSetlists(existing, parsed, () => `dup-${++seq}`)
  assert.equal(merged.next.length, 2)
  assert.notEqual(merged.addedIds[0], 'set-1')
  assert.throws(() => parseImportedSetlists('{not-json'), /JSON/)
})

test('stepBpmAtPlace increments/decrements only the targeted place with automatic carry and borrow', () => {
  assert.equal(stepBpmAtPlace(129.5, 1, 1), 130.5)
  assert.equal(stepBpmAtPlace(120.5, 1, -1), 119.5)
  assert.equal(stepBpmAtPlace(120.95, 0.1, 1), 121.05)
  assert.equal(stepBpmAtPlace(120.05, 0.1, -1), 119.95)
  assert.equal(stepBpmAtPlace(120.09, 0.01, 1), 120.1)
  assert.equal(stepBpmAtPlace(120, 0.01, -1), 119.99)
  assert.equal(stepBpmAtPlace(95.5, 10, 1), 105.5)
  assert.equal(stepBpmAtPlace(120, 100, 2), 300)
  assert.equal(stepBpmAtPlace(40, 10, -3), 30)
})
