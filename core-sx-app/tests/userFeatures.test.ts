import assert from 'node:assert/strict'
import { FX_DEFS, newSlot } from '../src/renderer/fx'
import * as U from '../src/renderer/userFeatures'

const mem = () => { const m = new Map<string, string>(); return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), raw: m } }
let n = 0; const ids = () => `id${++n}`
const theme = (name: string, bg = '#112233') => ({ name, mode: 'gradient', bg, line: '#2a333d', accent: '#fff', gs: '#000', ge: '#123', pixelSize: 6 })

// themes ---------------------------------------------------------------
{
  let list: U.UserTheme[] = []
  list = U.upsertUserTheme(list, theme('Night'), ids); list = U.upsertUserTheme(list, theme('Day', '#ffffff'), ids)
  assert.deepEqual(list.map((t) => t.name), ['Day', 'Night'], 'new themes go to the front')
  const idNight = list[1].id
  list = U.upsertUserTheme(list, theme('  night ', '#000000'), ids)
  assert.equal(list.length, 2); assert.equal(list[1].id, idNight); assert.equal(list[1].bg, '#000000'); assert.equal(list[1].name, 'night', 'same name overwrites in place')
  assert.equal(U.upsertUserTheme(list, theme('   '), ids), list, 'empty name ignored')
  assert.equal(U.upsertUserTheme(list, { ...theme('bad'), bg: 'red' }, ids).length, 2, 'invalid colour ignored')
  const s = mem(); U.saveUserThemes(list, s); assert.deepEqual(U.loadUserThemes(s), list)
  s.setItem(U.USER_THEMES_KEY, JSON.stringify([...list, { id: 'x', name: '', mode: 'a' }, null, 5, { ...list[0], pixelSize: 99 }]))
  const loaded = U.loadUserThemes(s); assert.equal(loaded.length, 3); assert.equal(loaded[2].pixelSize, 12, 'pixel size clamped')
  s.setItem(U.USER_THEMES_KEY, '{broken'); assert.deepEqual(U.loadUserThemes(s), [])
  assert.deepEqual(U.removeUserTheme(list, idNight).map((t) => t.name), ['Day'])
  let many: U.UserTheme[] = []; for (let i = 0; i < 60; i++) many = U.upsertUserTheme(many, theme(`t${i}`), ids); assert.equal(many.length, U.MAX_USER_THEMES)
}
// FX user presets ----------------------------------------------------
{
  const s = mem(); let m: U.FxUserPresets = {}
  m = U.upsertFxUserPreset(m, 'reverb', 'My Hall', { decay: 5, mix: 400, bogus: 9, size: 'x' as any }, ids)
  const p = m.reverb![0]
  assert.equal(p.p.decay, 5); assert.equal(p.p.mix, 100, 'clamped to the parameter range'); assert.ok(!('bogus' in p.p) && !('size' in p.p))
  m = U.upsertFxUserPreset(m, 'reverb', 'my hall', { decay: 2 }, ids)
  assert.equal(m.reverb!.length, 1); assert.equal(m.reverb![0].id, p.id); assert.equal(m.reverb![0].p.decay, 2)
  m = U.upsertFxUserPreset(m, 'delay', 'Slap', { time: 90 }, ids)
  U.saveFxUserPresets(m, s); assert.deepEqual(U.loadFxUserPresets(s), m)
  s.setItem(U.FX_USER_PRESETS_KEY, JSON.stringify({ nope: [{ id: '1', name: 'x', p: {} }], eq: 'bad', gate: [{ id: 'g', name: ' Tight ', p: { threshold: -200 } }] }))
  const l = U.loadFxUserPresets(s); assert.deepEqual(Object.keys(l), ['gate']); assert.equal(l.gate![0].p.threshold, FX_DEFS.gate.params[0].min); assert.equal(l.gate![0].name, 'Tight')
  m = U.removeFxUserPreset(m, 'delay', m.delay![0].id); assert.ok(!('delay' in m))
}
// clipboard --------------------------------------------------------------
{
  const a = newSlot('compressor'); a.p = { ...a.p, ratio: 8, threshold: -30 }
  const clip = U.copyFxParams(a)
  assert.equal(clip.type, 'compressor'); assert.equal(clip.p.ratio, 8); assert.equal(Object.keys(clip.p).length, FX_DEFS.compressor.params.length, 'all parameters, defaults included')
  const b = newSlot('compressor'); b.on = false
  const pasted = U.pasteFxParams(clip, b)
  assert.equal(pasted.p.ratio, 8); assert.equal(pasted.id, b.id); assert.equal(pasted.on, false)
  const other = newSlot('eq'); assert.equal(U.canPasteFx(clip, other), false); assert.equal(U.pasteFxParams(clip, other), other, 'other effect types are untouched')
  assert.equal(U.canPasteFx(null, b), false)
  const s = mem(); U.saveFxClip(clip, s); assert.deepEqual(U.loadFxClip(s), clip); s.setItem(U.FX_CLIP_KEY, '{"type":"zzz"}'); assert.equal(U.loadFxClip(s), null)
}
// UI sound toggle ----------------------------------------------------------
{
  const s = mem(); assert.equal(U.loadSoundEnabled(s), true, 'on by default'); U.saveSoundEnabled(false, s); assert.equal(U.loadSoundEnabled(s), false); U.saveSoundEnabled(true, s); assert.equal(U.loadSoundEnabled(s), true)
}
// stage mode -------------------------------------------------------------------
{
  const s = mem()
  assert.equal(U.loadStageMode(s), false); assert.equal(U.uiSoundsAllowed(s), true)
  U.saveStageMode(true, s); assert.equal(U.loadStageMode(s), true); assert.equal(U.uiSoundsAllowed(s), false, 'stage mode silences the UI sounds')
  U.saveStageMode(false, s); U.saveSoundEnabled(false, s); assert.equal(U.uiSoundsAllowed(s), false, 'the sound switch alone also silences')
  assert.equal(U.loadSoundEnabled(s), false, 'the sound switch itself is not changed by stage mode')
  const key = (o: Partial<{ key: string; metaKey: boolean; ctrlKey: boolean; altKey: boolean; repeat: boolean; target: unknown }> = {}) => ({ key: 's', metaKey: false, ctrlKey: false, altKey: false, repeat: false, target: { tagName: 'DIV' }, ...o })
  assert.equal(U.isStageShortcut(key()), true); assert.equal(U.isStageShortcut(key({ key: 'S' })), true)
  assert.equal(U.isStageShortcut(key({ metaKey: true })), false, '⌘S stays "save kit"'); assert.equal(U.isStageShortcut(key({ ctrlKey: true })), false); assert.equal(U.isStageShortcut(key({ altKey: true })), false)
  assert.equal(U.isStageShortcut(key({ repeat: true })), false); assert.equal(U.isStageShortcut(key({ key: 'a' })), false)
  for (const tag of ['INPUT', 'TEXTAREA', 'SELECT']) assert.equal(U.isStageShortcut(key({ target: { tagName: tag } })), false, `typing in ${tag}`)
  assert.equal(U.isStageShortcut(key({ target: { tagName: 'DIV', isContentEditable: true } })), false); assert.equal(U.isStageShortcut(key({ target: null })), true)
}
// slider default ------------------------------------------------------------
{
  assert.equal(U.parseSliderDefault('90', 0, 100, 1), 90); assert.equal(U.parseSliderDefault('0.5', 0.05, 0.95, 0.01), 0.5)
  assert.equal(U.parseSliderDefault('500', 0, 100, 1), 100); assert.equal(U.parseSliderDefault('-5', 25, 200, 1), 25)
  assert.equal(U.parseSliderDefault('15.4', 0, 30, 1), 15); assert.equal(U.parseSliderDefault(null, 0, 1, 1), null); assert.equal(U.parseSliderDefault('abc', 0, 1, 1), null); assert.equal(U.parseSliderDefault('', 0, 1, 1), null)
  assert.equal(U.parseSliderDefault('0.337', 0, 1, 0.001), 0.337)
}
for (const k of Object.keys(U.USER_FEATURE_L10N)) { const e = U.USER_FEATURE_L10N[k]; assert.ok(e.en && e.ja && e.ko, k) }
console.log('userFeatures: all checks passed')
