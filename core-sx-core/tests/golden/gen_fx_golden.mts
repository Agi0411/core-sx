import { FX_DEFS, FX_ORDER, newSlot, processChain, processSlot, eqResponseDb, defaultParams, paramToUnit, unitToParam, formatParam } from './fx.ts'
const sr = 44100
const sine = (f: number, amp: number, n: number) => { const x = new Float32Array(n); for (let i = 0; i < n; i++) x[i] = amp * Math.sin(2 * Math.PI * f * i / sr); return x }
function input(kind: string): Float32Array[] {
  const n = 4410
  if (kind === 'sine') return [sine(220, 0.5, n)]
  if (kind === 'stereo') return [sine(180, 0.6, n), sine(270, 0.4, n)]
  if (kind === 'burst') { // decaying burst then seeded hiss
    const x = new Float32Array(n); let seed = 1; const rnd = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647 - 0.5 }
    for (let i = 0; i < n; i++) x[i] = i < 1500 ? 0.8 * Math.sin(2 * Math.PI * 330 * i / sr) * Math.exp(-i / 700) : rnd() * 0.003
    return [x]
  }
  const x = new Float32Array(n); x[0] = 1; return [x]   // impulse
}
const summ = (chs: Float32Array[]) => ({
  len: chs.map(c => c.length),
  ch: chs.map(c => { let s = 0, q = 0, pk = 0; for (const v of c) { s += v; q += v * v; pk = Math.max(pk, Math.abs(v)) }
    const pts: number[] = []; const K = 48; for (let k = 0; k < K; k++) pts.push(c[Math.min(c.length - 1, Math.floor(k * c.length / K))]); return { sum: s, sumsq: q, peak: pk, pts } })
})
const cases: any[] = []
for (const t of FX_ORDER) {
  const def = FX_DEFS[t]
  const variants: [string, Record<string, number>][] = [['default', {}], ...def.presets.map(p => [p.name, p.p] as [string, Record<string, number>])]
  for (const [name, p] of variants) for (const kind of ['sine', 'burst', 'stereo', 'impulse']) {
    const s = newSlot(t); s.p = { ...s.p, ...p }
    cases.push({ id: `${t}/${name}/${kind}`, type: t, p: s.p, kind, out: summ(processSlot(s, input(kind), sr)) })
  }
}
// chains incl. limiter
const chain = (types: [string, Record<string, number>][]) => types.map(([t, p]) => { const s = newSlot(t as any); s.p = { ...s.p, ...p }; return s })
const chains: [string, [string, Record<string, number>][], string][] = [
  ['hot', [['compressor', { makeup: 24, threshold: -60 }], ['drive', { level: 6, drive: 40 }]], 'sine'],
  ['full', [['gate', {}], ['compressor', {}], ['eq', { m1g: 6 }], ['drive', {}], ['chorus', {}], ['delay', {}], ['reverb', { decay: 1 }]], 'burst'],
  ['bypass', [['reverb', {}]], 'sine'],
]
const chainCases = chains.map(([id, ty, kind]) => { const sl = chain(ty); if (id === 'bypass') sl[0].on = false; return { id, slots: sl.map(s => ({ id: s.id, type: s.type, on: s.on, p: s.p })), kind, out: summ(processChain(input(kind), sr, sl)) } })
const eqResp = [[{ ...defaultParams('eq'), m1f: 1000, m1g: 12, m1q: 1 }, 1000], [{ ...defaultParams('eq'), lg: 9, lf: 100 }, 40], [{ ...defaultParams('eq'), hg: -9, hf: 8000 }, 16000]].map(([p, f]: any) => ({ p, f, db: eqResponseDb(p, f, sr) }))
const knob = (() => { const s = FX_DEFS.compressor.params[2]; return { u: paramToUnit(s, 12), back: unitToParam(s, paramToUnit(s, 12)), fmt: [formatParam(FX_DEFS.eq.params[0], 1500), formatParam(FX_DEFS.compressor.params[1], 4), formatParam(FX_DEFS.gate.params[0], -42), formatParam(FX_DEFS.delay.params[1], 280), formatParam(FX_DEFS.delay.params[0], 2), formatParam(FX_DEFS.reverb.params[0], 1.8), formatParam(FX_DEFS.chorus.params[1], 50.4)] } })()
console.log(JSON.stringify({ sr, cases, chainCases, eqResp, knob }))
