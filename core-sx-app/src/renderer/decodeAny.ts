// Decodes the "bytes" the UI gets from window.spd.*.readFile / readWave.
// Tauri: those are 1-byte markers that remember the file path; the Rust decoder (wav, aiff, mp3, ogg, flac, m4a/aac, webm,
// opus with libopus) does the work and the result becomes an AudioBuffer. Only when Rust cannot decode the file does the
// web view's own decoder get the real bytes. Without the bridge (plain browser) the bytes are decoded as before.
export async function decodeAny(ctx: BaseAudioContext, bytes: Uint8Array): Promise<AudioBuffer> {
  const spd = (globalThis as any).window?.spd ?? (globalThis as any).spd
  const path: string | undefined = spd?.pathOfBytes?.(bytes)
  if (path && spd?.sound?.decode) {
    try {
      const d = await spd.sound.decode(path)
      if (d) {
        const b = ctx.createBuffer(d.channels.length, d.length, d.sampleRate)
        d.channels.forEach((c: Float32Array, i: number) => b.copyToChannel(c as any, i))
        return b
      }
    } catch { /* fall back to the web view decoder below */ }
    const raw: Uint8Array | null = await spd.sound.readFileRaw(path)
    if (!raw) throw new Error('audio file not found')
    bytes = raw
  }
  return ctx.decodeAudioData(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer)
}
