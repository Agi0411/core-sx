import test from 'node:test'
import assert from 'node:assert/strict'
import {
  applyMissingAudioResolutions,
  matchKitAudioFiles,
  mergeImportedKits,
  normalizeKitPreset,
  parseImportedKitFiles,
  type TransferAudioFile,
} from '../src/renderer/kitTransfer'

test('parseImportedKitFiles parses manifest and deduplicates ids', () => {
  const manifest = JSON.stringify({
    version: 1,
    kits: [
      {
        id: 'kit-1',
        name: 'Live Set',
        assignments: [{ main: { volume: 90, pan: 0, filePath: '/old/kick.wav', fileName: 'kick.wav' }, sub: { volume: 100, pan: 0 }, midiNote: 36 }],
        learnMap: [36, 37, 38, 39, 40, 41, 42, 43, 44, 45],
        editSettings: {},
      },
    ],
  })
  const dup = JSON.stringify({ id: 'kit-1', name: 'Live Set', assignments: [], learnMap: [], editSettings: {} })
  const extra = JSON.stringify({ id: 'kit-2', name: 'Worship', assignments: [], learnMap: [], editSettings: {} })
  const parsed = parseImportedKitFiles([
    { name: 'manifest.json', content: manifest },
    { name: 'Live Set.cxsxkit.json', content: dup },
    { name: 'Worship.cxsxkit.json', content: extra },
  ])
  assert.equal(parsed.length, 2)
  assert.equal(parsed[0].assignments.length, 10)
  assert.equal(parsed[0].assignments[0].main.fileName, 'kick.wav')
  assert.equal(parsed[1].name, 'Worship')
})

test('mergeImportedKits updates matching id or name and appends new ones', () => {
  const a = normalizeKitPreset({ id: 'a', name: 'Stage', assignments: [], learnMap: [], editSettings: {} })!
  const b = normalizeKitPreset({ id: 'b', name: 'Acoustic', assignments: [], learnMap: [], editSettings: {} })!
  const bUpdated = normalizeKitPreset({ id: 'foreign-id', name: 'acoustic', assignments: [], learnMap: [], editSettings: { k: 1 } })!
  const c = normalizeKitPreset({ id: 'c', name: 'Electro', assignments: [], learnMap: [], editSettings: {} })!
  const { merged, added, updated } = mergeImportedKits([a, b], [bUpdated, c])
  assert.equal(updated, 1)
  assert.equal(added, 1)
  assert.equal(merged.length, 3)
  assert.equal(merged[1].id, 'b')
  assert.deepEqual(merged[1].editSettings, { k: 1 })
})

test('matchKitAudioFiles auto-relinks matching filename and reports missing ones', async () => {
  const preset = normalizeKitPreset({
    id: 'k1',
    name: 'Tour',
    assignments: [
      {
        main: { volume: 100, pan: 0, filePath: '/other-mac/Samples/snare.wav', fileName: 'snare.wav' },
        sub: { volume: 80, pan: 10, filePath: '/other-mac/Samples/missing_sub.wav', fileName: 'missing_sub.wav' },
        midiNote: 36,
      },
    ],
    learnMap: [36],
    editSettings: {
      '0:main:/other-mac/Samples/snare.wav': { start: 0.1, end: 0.9, fadeIn: 0, fadeOut: 0, normalize: false, pitch: 2, speed: 1, fadeInCurve: 0.5, fadeOutCurve: 0.5 },
      '0:sub:/other-mac/Samples/missing_sub.wav': { start: 0, end: 1, fadeIn: 0, fadeOut: 0, normalize: true, pitch: 0, speed: 1.5, fadeInCurve: 0.5, fadeOutCurve: 0.5 },
    },
  })!
  const lib: TransferAudioFile[] = [
    { name: 'snare.wav', path: '/Users/local/Music/snare.wav', size: 123, extension: 'wav' },
  ]
  const res = await matchKitAudioFiles(preset, lib, async () => false)
  assert.equal(res.autoLinkedCount, 1)
  assert.equal(res.missing.length, 1)
  assert.equal(res.missing[0].fileName, 'missing_sub.wav')
  assert.equal(res.matchedPreset.assignments[0].main.filePath, '/Users/local/Music/snare.wav')
  assert.ok('0:main:/Users/local/Music/snare.wav' in res.matchedPreset.editSettings)

  const skipped = applyMissingAudioResolutions(res.matchedPreset, res.missing, {
    [res.missing[0].id]: { action: 'skip' },
  })
  assert.equal(skipped.assignments[0].sub.filePath, undefined)
  assert.equal('0:sub:/other-mac/Samples/missing_sub.wav' in skipped.editSettings, false)

  const relinked = applyMissingAudioResolutions(res.matchedPreset, res.missing, {
    [res.missing[0].id]: { action: 'relink', file: { name: 'alt_sub.wav', path: '/Users/local/alt_sub.wav', size: 50, extension: 'wav' } },
  })
  assert.equal(relinked.assignments[0].sub.filePath, '/Users/local/alt_sub.wav')
  assert.ok('0:sub:/Users/local/alt_sub.wav' in relinked.editSettings)
})
