import test from 'node:test'
import assert from 'node:assert/strict'
import { UI_STYLE_OPTIONS, normalizeUiStyle, uiStylePalette } from '../src/renderer/uiStyles'

test('UI_STYLE_OPTIONS includes system, apple, 8 base styles, and 5 game styles without parentheses', () => {
  const ids = UI_STYLE_OPTIONS.map((o) => o.id)
  assert.deepEqual(ids, [
    'system',
    'apple',
    'agentql',
    'authkit',
    'factory',
    'discord',
    'graphite',
    'fey',
    'monad',
    'ui',
    'gta6',
    'mhwild',
    'pokemon',
    'dmc',
    'ff7r',
  ])
  for (const opt of UI_STYLE_OPTIONS) {
    assert.ok(!/[()（）]/.test(opt.label), `label should not contain parentheses: ${opt.label}`)
  }
})

test('normalizeUiStyle and uiStylePalette resolve valid and fallback values', () => {
  assert.equal(normalizeUiStyle('AgentQL'), 'agentql')
  assert.equal(normalizeUiStyle('monad'), 'monad')
  assert.equal(normalizeUiStyle('GTA6'), 'gta6')
  assert.equal(normalizeUiStyle('ff7r'), 'ff7r')
  assert.equal(normalizeUiStyle('unknown'), 'system')
  assert.equal(normalizeUiStyle(null), 'system')
  assert.equal(uiStylePalette('monad').bg, '#f6f3f1')
  assert.equal(uiStylePalette('ui').bg, '#f5f5f5')
  assert.equal(uiStylePalette('factory').bg, '#101010')
  assert.equal(uiStylePalette('ff7r').line, '#14b8a6')
})
