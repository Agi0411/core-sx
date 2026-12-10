import assert from 'node:assert/strict'
import { decodeAny } from '../ui-features/decodeAny'
import { unpackDecoded } from '../src/decodeFormat'

// ---- wire format -----------------------------------------------------------------------
{
  const frames = 3, ch = 2, buf = new ArrayBuffer(12 + ch * frames * 4), dv = new DataView(buf)
  dv.setUint32(0, ch, true); dv.setUint32(4, 44100, true); dv.setUint32(8, frames, true)
  ;[0.5, -0.25, 1, 0, 0.125, -1].forEach((v, i) => dv.setFloat32(12 + i * 4, v, true))
  const d = unpackDecoded(buf)!
  assert.equal(d.sampleRate, 44100); assert.equal(d.length, 3); assert.equal(d.channels.length, 2)
  assert.deepEqual(Array.from(d.channels[0]), [0.5, -0.25, 1]); assert.deepEqual(Array.from(d.channels[1]), [0, 0.125, -1])
  assert.equal(unpackDecoded(new ArrayBuffer(0)), null, 'empty = file not found'); assert.equal(unpackDecoded(new ArrayBuffer(11)), null)
  assert.equal(unpackDecoded(buf.slice(0, 20)), null, 'truncated sample data is rejected')
  const zero = new ArrayBuffer(12); assert.equal(unpackDecoded(zero), null, 'zero channels / frames')
}

// ---- decodeAny -----------------------------------------------------------------------------
const calls: string[] = []
const fakeCtx = {
  createBuffer: (ch: number, length: number, sr: number) => { calls.push(`createBuffer ${ch}/${length}/${sr}`); const data: Float32Array[] = Array.from({ length: ch }, () => new Float32Array(length)); return { numberOfChannels: ch, length, sampleRate: sr, data, copyToChannel: (c: Float32Array, i: number) => data[i].set(c) } },
  decodeAudioData: async (ab: ArrayBuffer) => { calls.push(`webDecode ${ab.byteLength}`); return { fromWeb: true } },
} as any
const marker = (name: string) => { const m = new Uint8Array(1); paths.set(m, name); return m }
const paths = new WeakMap<object, string>()
const setSpd = (over: any = {}) => { (globalThis as any).spd = { pathOfBytes: (b: Uint8Array) => paths.get(b), sound: { decode: async () => null, readFileRaw: async () => null, ...over } } }
;(async () => {
  // 1) marker + Rust decode: an AudioBuffer built from the Rust samples, the web decoder is never involved
  setSpd({ decode: async (p: string) => { calls.push(`rust ${p}`); return { channels: [new Float32Array([0.1, 0.2, 0.3]), new Float32Array([-0.1, -0.2, -0.3])], sampleRate: 48000, length: 3 } } })
  let b: any = await decodeAny(fakeCtx, marker('/a/loop.opus'))
  assert.deepEqual(calls, ['rust /a/loop.opus', 'createBuffer 2/3/48000']); assert.equal(b.sampleRate, 48000)
  assert.ok(Math.abs(b.data[0][1] - 0.2) < 1e-6 && Math.abs(b.data[1][2] + 0.3) < 1e-6, 'samples copied per channel')
  // 2) Rust cannot decode it → real bytes are fetched and the web view decoder gets them
  calls.length = 0
  setSpd({ decode: async () => { throw new Error('unsupported') }, readFileRaw: async (p: string) => { calls.push(`raw ${p}`); return new Uint8Array([1, 2, 3, 4]) } })
  b = await decodeAny(fakeCtx, marker('/a/odd.ogg')); assert.deepEqual(calls, ['raw /a/odd.ogg', 'webDecode 4']); assert.equal(b.fromWeb, true)
  // 3) file vanished between the check and the decode → clear error, no crash in the web decoder
  setSpd({ decode: async () => null, readFileRaw: async () => null })
  await assert.rejects(() => decodeAny(fakeCtx, marker('/gone.wav')), /not found/)
  // 4) ordinary bytes (not a marker, e.g. plain browser build) go straight to the web decoder, honouring byteOffset
  calls.length = 0; setSpd()
  const whole = new Uint8Array([9, 9, 7, 7, 7, 9]); b = await decodeAny(fakeCtx, whole.subarray(2, 5)); assert.deepEqual(calls, ['webDecode 3'])
  // 5) no bridge at all
  delete (globalThis as any).spd; calls.length = 0; b = await decodeAny(fakeCtx, new Uint8Array(5)); assert.deepEqual(calls, ['webDecode 5'])
  console.log('decodeAny: all checks passed')
})().catch((e) => { console.error(e); process.exit(1) })
