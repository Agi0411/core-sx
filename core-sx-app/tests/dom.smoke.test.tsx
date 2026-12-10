import { JSDOM } from 'jsdom'
const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
const g: any = globalThis
for (const k of ['window', 'document', 'localStorage', 'HTMLInputElement', 'Event', 'CustomEvent', 'MouseEvent', 'KeyboardEvent', 'HTMLElement']) { try { g[k] = (dom.window as any)[k] } catch { Object.defineProperty(g, k, { value: (dom.window as any)[k], configurable: true }) } }
g.IS_REACT_ACT_ENVIRONMENT = true
const assert = (await import('node:assert/strict')).default
const React = (await import('react')).default
const { act, useState } = await import('react')
const { createRoot } = await import('react-dom/client')
const U = await import('../src/renderer/userFeatures')
const V = await import('../src/renderer/UserFeatureViews')
const R = await import('../src/renderer/RadialAssignWheel')

const tr = (zh: string) => zh
const root = createRoot(document.getElementById('root')!)
const render = async (el: React.ReactElement) => { await act(async () => { root.render(el) }) }
const q = <T extends Element>(s: string) => document.querySelector(s) as T
const click = async (el: Element) => { await act(async () => { el.dispatchEvent(new (dom.window as any).MouseEvent('click', { bubbles: true })) }) }
const type = async (el: HTMLInputElement, v: string) => { await act(async () => { Object.getOwnPropertyDescriptor(dom.window.HTMLInputElement.prototype, 'value')!.set!.call(el, v); el.dispatchEvent(new (dom.window as any).Event('input', { bubbles: true })) }) }

// 1) double-click on a React-controlled slider resets it through onChange
const off = U.installSliderDoubleClickReset(document)
function Demo() { const [v, setV] = useState(37); return <div><input id="s" type="range" min="0" max="100" step="1" data-default="90" value={v} onChange={e => setV(Number(e.target.value))} /><b id="out">{v}</b><input id="n" type="range" min="0" max="1" value="1" readOnly /></div> }
await render(<Demo />)
assert.equal(q('#out').textContent, '37')
await act(async () => { q('#s').dispatchEvent(new (dom.window as any).MouseEvent('dblclick', { bubbles: true, cancelable: true })) })
assert.equal(q('#out').textContent, '90', 'slider reset to its data-default through React state')
await act(async () => { q('#n').dispatchEvent(new (dom.window as any).MouseEvent('dblclick', { bubbles: true, cancelable: true })) })   // no data-default: untouched
off()

// 2) my themes: save, list, apply, delete, overwrite
let applied: any = null
const cur = { mode: 'gradient', bg: '#112233', line: '#2a333d', accent: '#ffffff', gs: '#000000', ge: '#123456', pixelSize: 6 }
await render(<V.UserThemeSection tr={tr} current={cur} onApply={t => { applied = t }} />)
assert.ok(q('.theme-user-empty'), 'empty state')
assert.ok(q<HTMLButtonElement>('.theme-user-save button').disabled, 'save needs a name')
await type(q('.theme-user-save input'), '  Night Stage ')
await click(q('.theme-user-save button'))
assert.equal(U.loadUserThemes().length, 1); assert.equal(U.loadUserThemes()[0].name, 'Night Stage'); assert.equal(q<HTMLInputElement>('.theme-user-save input').value, '', 'input cleared after saving')
assert.ok(q('.theme-preset.active'), 'a saved theme equal to the current colours is highlighted')
await click(q('.theme-user-item .theme-preset')); assert.equal(applied.bg, '#112233'); assert.equal(applied.pixelSize, 6)
await render(<V.UserThemeSection tr={tr} current={{ ...cur, bg: '#ffffff' }} onApply={t => { applied = t }} />)
await type(q('.theme-user-save input'), 'night stage'); await click(q('.theme-user-save button'))
assert.equal(U.loadUserThemes().length, 1, 'same name overwrites'); assert.equal(U.loadUserThemes()[0].bg, '#ffffff')
await click(q('.theme-user-del')); assert.equal(U.loadUserThemes().length, 0); assert.ok(q('.theme-user-empty'))

// 3) UI sound switch
await render(<V.SoundToggleRow tr={tr} />)
assert.equal(q<HTMLInputElement>('.sx-switch').checked, true); assert.equal(U.loadSoundEnabled(), true)
await click(q('.sx-switch')); assert.equal(U.loadSoundEnabled(), false, 'off is remembered')
await render(<V.SoundToggleRow tr={tr} />); assert.equal(q<HTMLInputElement>('.sx-switch').checked, false, 'and restored on the next visit')

// 4) name dialog + FX clipboard hook
let named = ''; let cancelled = false
await render(<V.NameDialog tr={tr} eyebrow="FX PRESET" title="t" onConfirm={n => { named = n }} onCancel={() => { cancelled = true }} />)
assert.ok(q<HTMLButtonElement>('.kit-save-actions .btn.primary').disabled)
await type(q('.kit-save-name'), ' My Hall '); await click(q('.kit-save-actions .btn.primary')); assert.equal(named, 'My Hall')
await click(q('.kit-save-modal-backdrop')); assert.equal(cancelled, true, 'clicking outside cancels')
let seen: any = 'unset'
function Probe() { seen = V.useFxClip(); return null }
await render(<Probe />); assert.equal(seen, null)
await act(async () => { U.saveFxClip({ type: 'delay', p: { time: 120 } }) }); assert.equal(seen.type, 'delay'); assert.equal(seen.p.time, 120, 'the hook follows new copies')
// 5) stage mode button + the S key (only while the button is mounted = on the SPD Pad page)
await render(<div><V.StageModeButton tr={tr} /><input id="t" /></div>)
const press = async (key: string, target: Element, init: any = {}) => { await act(async () => { const ev = new (dom.window as any).KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init }); target.dispatchEvent(ev) }) }
assert.equal(q('.stage-mode-btn').getAttribute('aria-pressed'), 'false'); assert.equal(U.loadStageMode(), false)
await press('s', document.body); assert.equal(q('.stage-mode-btn').getAttribute('aria-pressed'), 'true'); assert.equal(U.loadStageMode(), true); assert.ok(q('.stage-mode-btn.on')); assert.equal(U.uiSoundsAllowed(), false)
await press('s', q('#t')); assert.equal(U.loadStageMode(), true, 'typing S in a text field does not toggle')
await press('s', document.body, { metaKey: true }); assert.equal(U.loadStageMode(), true, '⌘S is not the stage shortcut')
await press('s', document.body); assert.equal(U.loadStageMode(), false, 'S again turns it off')
await click(q('.stage-mode-btn')); assert.equal(U.loadStageMode(), true, 'click works too'); await click(q('.stage-mode-btn')); assert.equal(U.loadStageMode(), false)
await render(<div />); await press('s', document.body); assert.equal(U.loadStageMode(), false, 'no button mounted (other page) = the key does nothing')
// 6) dual-ring radial assign wheel geometry (inner/outer configurable, hub = null)
assert.equal(R.resolveRadialHit(0, 0), null)
assert.deepEqual(R.resolveRadialHit(0, -85), { padIndex: 0, layer: 'main' })
assert.deepEqual(R.resolveRadialHit(0, -165), { padIndex: 0, layer: 'sub' })
assert.deepEqual(R.resolveRadialHit(0, 85, 'sub-inner'), { padIndex: 5, layer: 'sub' })
assert.deepEqual(R.resolveRadialHit(0, 165, 'sub-inner'), { padIndex: 5, layer: 'main' })
console.log('dom smoke test: all checks passed')
process.exit(0)
