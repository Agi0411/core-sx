import test from 'node:test'
import assert from 'node:assert/strict'
import {
  isSpdMidiPort,
  pickPreferredMidiPort,
  resolveExternalPadHitIndex,
  shouldHandleExternalMidiInput,
} from '../src/renderer/midiController'

test('shouldHandleExternalMidiInput allows any open MIDI input when app control is enabled', () => {
  assert.equal(shouldHandleExternalMidiInput(true, true), true)
  assert.equal(shouldHandleExternalMidiInput(false, true), false)
  assert.equal(shouldHandleExternalMidiInput(true, false), false)
})

test('pickPreferredMidiPort prioritizes saved port, then SPD-SX, then external controller over IAC', () => {
  const ports = [
    { index: 0, name: 'IAC Driver Bus 1' },
    { index: 1, name: 'nanoPAD2 PAD' },
    { index: 2, name: 'SPD-SX' },
  ]
  assert.equal(pickPreferredMidiPort(ports, 'nanoPAD2 PAD')?.name, 'nanoPAD2 PAD')
  assert.equal(pickPreferredMidiPort(ports, null)?.name, 'SPD-SX')

  const withoutSpd = [
    { index: 0, name: 'IAC Driver Bus 1' },
    { index: 1, name: 'nanoPAD2 PAD' },
  ]
  assert.equal(pickPreferredMidiPort(withoutSpd, null)?.name, 'nanoPAD2 PAD')
  assert.equal(isSpdMidiPort('nanoPAD2 PAD'), false)
  assert.equal(isSpdMidiPort('SPD-SX'), true)
})

test('resolveExternalPadHitIndex matches default notes, learned notes, and editor kit pads', () => {
  const assignments = Array.from({ length: 10 }, () => ({}))
  assert.equal(
    resolveExternalPadHitIndex({ note: 36, channel: 1, activePage: 'spdPad', assignments }),
    0,
  )
  assert.equal(
    resolveExternalPadHitIndex({ note: 45, channel: 10, activePage: 'midi', assignments }),
    9,
  )
  assert.equal(
    resolveExternalPadHitIndex({
      note: 60,
      channel: 1,
      activePage: 'spdPad',
      learnedNotes: [60, 62],
      assignments,
    }),
    0,
  )
})
