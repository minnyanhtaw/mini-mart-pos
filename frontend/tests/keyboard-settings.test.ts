import test from 'node:test'
import assert from 'node:assert/strict'
import {
  DEFAULT_KEYBOARD_SETTINGS,
  hasEnterSuffix,
  matchesCheckoutShortcut,
  matchesPrintShortcut,
  normalizeBarcodeInput,
  normalizeKeyboardSettings,
} from '../src/lib/keyboard-settings.ts'

test('default settings enable scanner auto-submit', () => {
  const settings = normalizeKeyboardSettings({})
  assert.equal(settings.scannerAutoSubmit, true)
  assert.equal(DEFAULT_KEYBOARD_SETTINGS.scannerAutoSubmit, true)
})

test('scannerAutoSubmit checkbox value is preserved', () => {
  const settings = normalizeKeyboardSettings({ scannerAutoSubmit: false })
  assert.equal(settings.scannerAutoSubmit, false)
})

test('legacy scannerNoEnterTimeoutMs 0 means Enter required', () => {
  assert.equal(normalizeKeyboardSettings({ scannerNoEnterTimeoutMs: 0 }).scannerAutoSubmit, false)
})

test('legacy scannerNoEnterTimeoutMs greater than zero means auto-submit', () => {
  assert.equal(normalizeKeyboardSettings({ scannerNoEnterTimeoutMs: 60 }).scannerAutoSubmit, true)
  assert.equal(normalizeKeyboardSettings({ scannerNoEnterTimeoutMs: 250 }).scannerAutoSubmit, true)
})

test('no legacy setting uses default true', () => {
  assert.equal(normalizeKeyboardSettings({}).scannerAutoSubmit, true)
})

test('existing keyboard preferences are preserved across migration', () => {
  const after = normalizeKeyboardSettings({ scannerNoEnterTimeoutMs: 300, shortcutsEnabled: false, autoFocusBarcode: false })
  assert.equal(after.shortcutsEnabled, false)
  assert.equal(after.autoFocusBarcode, false)
  assert.equal(after.scannerAutoSubmit, true)
})

test('migration does not reset other keyboard preferences', () => {
  const legacy = {
    shortcutsEnabled: true,
    autoFocusBarcode: true,
    scannerNoEnterTimeoutMs: 0,
    checkoutShortcut: 'F7' as const,
    printShortcut: 'F10' as const,
    confirmCheckoutWithCtrlEnter: false,
  }
  const settings = normalizeKeyboardSettings(legacy)
  assert.equal(settings.scannerAutoSubmit, false)
  assert.equal(settings.checkoutShortcut, 'F7')
  assert.equal(settings.printShortcut, 'F10')
  assert.equal(settings.confirmCheckoutWithCtrlEnter, false)
})

test('invalid legacy timeout is treated as no legacy setting', () => {
  assert.equal(normalizeKeyboardSettings({ scannerNoEnterTimeoutMs: -5 }).scannerAutoSubmit, true)
})

test('default settings use F8 checkout and F9 print', () => {
  const settings = normalizeKeyboardSettings({})
  assert.equal(settings.checkoutShortcut, 'F8')
  assert.equal(settings.printShortcut, 'F9')
  assert.equal(matchesPrintShortcut('F9', settings), true)
  assert.equal(matchesPrintShortcut('F8', settings), false)
  assert.equal(matchesCheckoutShortcut('F8', settings), true)
})

test('F9 checkout moves print shortcut to F10', () => {
  const settings = normalizeKeyboardSettings({ checkoutShortcut: 'F9' })
  assert.equal(settings.checkoutShortcut, 'F9')
  assert.equal(settings.printShortcut, 'F10')
  assert.equal(matchesCheckoutShortcut('F9', settings), true)
  assert.equal(matchesPrintShortcut('F9', settings), false)
  assert.equal(matchesPrintShortcut('F10', settings), true)
})

test('explicit print shortcut is kept when it does not conflict', () => {
  const settings = normalizeKeyboardSettings({ checkoutShortcut: 'F7', printShortcut: 'F11' })
  assert.equal(settings.checkoutShortcut, 'F7')
  assert.equal(settings.printShortcut, 'F11')
  assert.equal(matchesPrintShortcut('F11', settings), true)
  assert.equal(matchesPrintShortcut('F9', settings), false)
})

test('normalizeBarcodeInput strips CR/LF and trims', () => {
  assert.equal(normalizeBarcodeInput('1234\r\n'), '1234')
  assert.equal(normalizeBarcodeInput('\n1234\r'), '1234')
  assert.equal(normalizeBarcodeInput('  1234  '), '1234')
})

test('hasEnterSuffix detects CR/LF', () => {
  assert.equal(hasEnterSuffix('1234\r'), true)
  assert.equal(hasEnterSuffix('1234\n'), true)
  assert.equal(hasEnterSuffix('1234'), false)
})

test('invalid shortcut values fall back to defaults', () => {
  const settings = normalizeKeyboardSettings({ checkoutShortcut: 'F1', printShortcut: 'F2' } as never)
  assert.deepEqual(settings, DEFAULT_KEYBOARD_SETTINGS)
})
