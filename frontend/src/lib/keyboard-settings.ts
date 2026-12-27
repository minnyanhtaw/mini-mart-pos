export type KeyboardSettings = {
  shortcutsEnabled: boolean
  autoFocusBarcode: boolean
  scannerAutoSubmit: boolean
  checkoutShortcut: 'F8' | 'F7' | 'F9'
  printShortcut: 'F9' | 'F10' | 'F11'
  confirmCheckoutWithCtrlEnter: boolean
}

export type LegacyKeyboardSettings = Partial<KeyboardSettings> & { scannerNoEnterTimeoutMs?: number }

export type LastScanInfo = {
  code: string
  length: number
  avgGapMs: number
  outcome: 'submitted' | 'discarded' | 'enter'
  at: number
}

export const DEFAULT_KEYBOARD_SETTINGS: KeyboardSettings = {
  shortcutsEnabled: true,
  autoFocusBarcode: true,
  scannerAutoSubmit: true,
  checkoutShortcut: 'F8',
  printShortcut: 'F9',
  confirmCheckoutWithCtrlEnter: true,
}

export const KEYBOARD_SETTINGS_KEY = 'mini-mart-keyboard-settings'
export const KEYBOARD_SETTINGS_EVENT = 'mini-mart-keyboard-settings-changed'
export const LAST_SCAN_KEY = 'mini-mart-last-scan'
export const LAST_SCAN_EVENT = 'mini-mart-last-scan-changed'

export function normalizeKeyboardSettings(input: LegacyKeyboardSettings | null | undefined): KeyboardSettings {
  const raw = input || {}
  return {
    shortcutsEnabled: typeof raw.shortcutsEnabled === 'boolean' ? raw.shortcutsEnabled : DEFAULT_KEYBOARD_SETTINGS.shortcutsEnabled,
    autoFocusBarcode: typeof raw.autoFocusBarcode === 'boolean' ? raw.autoFocusBarcode : DEFAULT_KEYBOARD_SETTINGS.autoFocusBarcode,
    scannerAutoSubmit: (() => {
      if (typeof raw.scannerAutoSubmit === 'boolean') return raw.scannerAutoSubmit
      const timeout = typeof raw.scannerNoEnterTimeoutMs === 'number' ? raw.scannerNoEnterTimeoutMs : undefined
      if (timeout === undefined || timeout < 0) return DEFAULT_KEYBOARD_SETTINGS.scannerAutoSubmit
      return timeout > 0
    })(),
    checkoutShortcut: raw.checkoutShortcut === 'F7' || raw.checkoutShortcut === 'F9' ? raw.checkoutShortcut : 'F8',
    printShortcut: (() => {
      const checkout = raw.checkoutShortcut === 'F7' || raw.checkoutShortcut === 'F9' ? raw.checkoutShortcut : 'F8'
      const print = raw.printShortcut === 'F9' || raw.printShortcut === 'F10' || raw.printShortcut === 'F11' ? raw.printShortcut : 'F9'
      if (print !== checkout) return print
      return checkout === 'F9' ? 'F10' : print
    })(),
    confirmCheckoutWithCtrlEnter: typeof raw.confirmCheckoutWithCtrlEnter === 'boolean'
      ? raw.confirmCheckoutWithCtrlEnter
      : DEFAULT_KEYBOARD_SETTINGS.confirmCheckoutWithCtrlEnter,
  }
}

export function getKeyboardSettings(): KeyboardSettings {
  try {
    const raw = typeof localStorage !== 'undefined' ? localStorage.getItem(KEYBOARD_SETTINGS_KEY) : null
    return normalizeKeyboardSettings(raw ? JSON.parse(raw) : null)
  } catch {
    return { ...DEFAULT_KEYBOARD_SETTINGS }
  }
}

export function saveKeyboardSettings(patch: Partial<KeyboardSettings>): KeyboardSettings {
  const next = normalizeKeyboardSettings({ ...getKeyboardSettings(), ...patch })
  try {
    localStorage.setItem(KEYBOARD_SETTINGS_KEY, JSON.stringify(next))
    if (typeof window !== 'undefined') window.dispatchEvent(new Event(KEYBOARD_SETTINGS_EVENT))
  } catch {
    // keep in-memory defaults if storage is unavailable
  }
  return next
}

export function getLastScan(): LastScanInfo | null {
  try {
    const raw = typeof localStorage !== 'undefined' ? localStorage.getItem(LAST_SCAN_KEY) : null
    if (!raw) return null
    const parsed = JSON.parse(raw) as LastScanInfo
    if (typeof parsed?.code !== 'string' || typeof parsed?.length !== 'number') return null
    return parsed
  } catch {
    return null
  }
}

export function saveLastScan(info: Omit<LastScanInfo, 'at'>): LastScanInfo {
  const next: LastScanInfo = { ...info, at: Date.now() }
  try {
    localStorage.setItem(LAST_SCAN_KEY, JSON.stringify(next))
    if (typeof window !== 'undefined') window.dispatchEvent(new Event(LAST_SCAN_EVENT))
  } catch {
    return next
  }
  return next
}

export function normalizeBarcodeInput(raw: string): string {
  return raw.replace(/[\r\n]+/g, '').trim()
}

export function hasEnterSuffix(raw: string): boolean {
  return /[\r\n]/.test(raw)
}

export function isEditableElement(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  if (target.isContentEditable || target.closest('[contenteditable="true"]')) return true
  const tag = target.tagName
  if (tag === 'TEXTAREA' || tag === 'SELECT') return true
  if (tag === 'INPUT') {
    const type = (target as HTMLInputElement).type.toLowerCase()
    return !['button', 'submit', 'reset', 'checkbox', 'radio', 'file', 'image'].includes(type)
  }
  return false
}

export function isPrintableScannerChar(event: { key: string; ctrlKey?: boolean; metaKey?: boolean; altKey?: boolean }): boolean {
  return !event.ctrlKey && !event.metaKey && !event.altKey && event.key.length === 1
}

export function isEnterKey(key: string): boolean {
  return key === 'Enter' || key === 'NumpadEnter' || key === '\r' || key === '\n'
}

export function matchesCheckoutShortcut(key: string, settings: KeyboardSettings): boolean {
  return key === settings.checkoutShortcut
}

export function matchesPrintShortcut(key: string, settings: KeyboardSettings): boolean {
  return key === settings.printShortcut && settings.printShortcut !== settings.checkoutShortcut
}
