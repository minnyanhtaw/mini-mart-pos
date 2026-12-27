import { useEffect, useState } from 'react'
import {
  getKeyboardSettings,
  getLastScan,
  KEYBOARD_SETTINGS_EVENT,
  LAST_SCAN_EVENT,
  saveKeyboardSettings,
  type KeyboardSettings,
  type LastScanInfo,
} from '@/lib/keyboard-settings'

export function useKeyboardSettings(): [KeyboardSettings, (patch: Partial<KeyboardSettings>) => void] {
  const [settings, setSettings] = useState<KeyboardSettings>(getKeyboardSettings)

  useEffect(() => {
    const sync = () => setSettings(getKeyboardSettings())
    window.addEventListener(KEYBOARD_SETTINGS_EVENT, sync)
    window.addEventListener('storage', sync)
    return () => {
      window.removeEventListener(KEYBOARD_SETTINGS_EVENT, sync)
      window.removeEventListener('storage', sync)
    }
  }, [])

  return [settings, (patch) => setSettings(saveKeyboardSettings(patch))]
}

export function useLastScan(): LastScanInfo | null {
  const [lastScan, setLastScan] = useState<LastScanInfo | null>(getLastScan)

  useEffect(() => {
    const sync = () => setLastScan(getLastScan())
    window.addEventListener(LAST_SCAN_EVENT, sync)
    window.addEventListener('storage', sync)
    return () => {
      window.removeEventListener(LAST_SCAN_EVENT, sync)
      window.removeEventListener('storage', sync)
    }
  }, [])

  return lastScan
}
