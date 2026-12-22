import test from 'node:test'
import assert from 'node:assert/strict'
import { isBrowserKey } from '../src/renderer/src/browserKeys.js'

const key = (o) => ({ key: '', code: '', ctrlKey: false, altKey: false, ...o })

test('browser shortcuts are caught on any keyboard layout', () => {
  assert.ok(isBrowserKey(key({ ctrlKey: true, code: 'KeyP', key: 'ح' })))
  assert.ok(isBrowserKey(key({ ctrlKey: true, code: 'KeyF', key: 'f' })))
  assert.ok(isBrowserKey(key({ key: 'F5' })))
  assert.ok(isBrowserKey(key({ altKey: true, key: 'ArrowLeft' })))
})

test('editing and the app\'s own keys pass', () => {
  for (const code of ['KeyA', 'KeyC', 'KeyV', 'KeyX', 'KeyZ', 'KeyY']) assert.ok(!isBrowserKey(key({ ctrlKey: true, code })))
  assert.ok(!isBrowserKey(key({ altKey: true, code: 'Digit1', key: '1' })))
  assert.ok(!isBrowserKey(key({ key: 'ArrowDown' })))
  assert.ok(!isBrowserKey(key({ key: 'Escape' })))
})
