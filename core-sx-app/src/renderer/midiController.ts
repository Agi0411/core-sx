export interface SimpleMidiPort {
  index: number
  name: string
}

const SPD_PORT_RE = /SPD[- ]SX|SPD[- ]SX SE|SPD[- ]SX Special|Roland SPD/i
const VIRTUAL_SKIP_RE = /^IAC Driver\b|^Core SX$/i

export const LAST_MIDI_INPUT_KEY = 'core-sx-last-midi-input'

export function isSpdMidiPort(name: string): boolean {
  return SPD_PORT_RE.test(name)
}

/**
 * Picks the best MIDI port: exact saved name first, then Roland SPD-SX,
 * then any external hardware controller (skipping IAC Driver / Core SX), then first port.
 */
export function pickPreferredMidiPort<T extends SimpleMidiPort>(
  ports: T[],
  preferredName?: string | null,
): T | null {
  if (!ports.length) return null
  if (preferredName) {
    const exact = ports.find((p) => p.name === preferredName)
    if (exact) return exact
  }
  const spd = ports.find((p) => SPD_PORT_RE.test(p.name))
  if (spd) return spd
  const hardware = ports.find((p) => !VIRTUAL_SKIP_RE.test(p.name.trim()))
  return hardware || ports[0]
}

export function shouldHandleExternalMidiInput(midiAppControl: boolean, inputOpen: boolean): boolean {
  return midiAppControl && inputOpen
}

export function resolveExternalPadHitIndex(opts: {
  note: number
  channel: number
  activePage: string
  learnedNotes?: number[]
  kitPads?: Array<{ noteNumber: number; midiChannel: number }>
  assignments: Array<{ midiNote?: number; midiChannel?: number }>
}): number {
  const learned = opts.learnedNotes || []
  const learnedIndex = learned.findIndex((n) => n === opts.note)
  if (learnedIndex >= 0) return learnedIndex

  if (opts.activePage === 'editor' && opts.kitPads) {
    return opts.kitPads.findIndex(
      (p) =>
        p.noteNumber === opts.note &&
        (p.midiChannel === -1 || p.midiChannel === opts.channel - 1 || p.midiChannel === opts.channel),
    )
  }

  return opts.assignments.findIndex(
    (a, i) =>
      (a.midiNote ?? 36 + i) === opts.note &&
      (a.midiChannel == null || a.midiChannel === opts.channel),
  )
}
