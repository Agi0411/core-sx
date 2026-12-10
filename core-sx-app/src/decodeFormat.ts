// Wire format of `sound_decode` (see core-sx-core `pack_decoded`): [u32 channels][u32 sampleRate][u32 frames] + planar f32 LE.
export interface DecodedAudio { channels: Float32Array[]; sampleRate: number; length: number }
export function unpackDecoded(buf: ArrayBuffer): DecodedAudio | null {
  if (buf.byteLength < 12) return null                       // empty = file not found
  const dv = new DataView(buf)
  const ch = dv.getUint32(0, true), sampleRate = dv.getUint32(4, true), length = dv.getUint32(8, true)
  if (!ch || !sampleRate || !length || buf.byteLength < 12 + ch * length * 4) return null
  return { channels: Array.from({ length: ch }, (_, i) => new Float32Array(buf, 12 + i * length * 4, length)), sampleRate, length }
}
