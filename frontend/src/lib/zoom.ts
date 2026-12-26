import { tauriInvoke, isTauri, recordDiagnostic } from './tauri'

type ZoomLevel = 0.75 | 0.85 | 0.9 | 0.95 | 1 | 1.1 | 1.25 | 1.5

const ZOOM_STEP = 0.1
const ZOOM_MIN = 0.75
const ZOOM_MAX = 1.5
const ZOOM_DEFAULT = 1

const clampZoom = (level: number): number => Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, level))

const snapZoom = (level: number): number => {
  const snapped = Math.round((level - ZOOM_MIN) / ZOOM_STEP) * ZOOM_STEP + ZOOM_MIN
  return clampZoom(snapped)
}

let currentZoom = ZOOM_DEFAULT

export const getCurrentZoom = (): number => currentZoom

export const applyZoom = (level: number): void => {
  currentZoom = clampZoom(level)
  if (typeof document !== 'undefined' && document.documentElement) {
    document.documentElement.style.zoom = `${currentZoom * 100}%`
  }
}

export const resetZoom = (): number => {
  applyZoom(ZOOM_DEFAULT)
  return ZOOM_DEFAULT
}

export const zoomIn = (): number => {
  applyZoom(currentZoom + ZOOM_STEP)
  return currentZoom
}

export const zoomOut = (): number => {
  applyZoom(currentZoom - ZOOM_STEP)
  return currentZoom
}

export const initDesktopZoom = async (): Promise<void> => {
  if (!isTauri()) return

  try {
    const saved = await tauriInvoke<number>('zoom_get')
    if (Number.isFinite(saved)) {
      applyZoom(saved)
    }
  } catch (err) {
    recordDiagnostic('zoom', 'Failed to load persisted zoom level', String(err))
  }

  window.addEventListener('keydown', (event) => {
    if (!event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return

    const key = event.key

    if (key === '+' || key === '=') {
      event.preventDefault()
      void tauriInvoke<number>('zoom_in').then((next) => {
        applyZoom(next)
      }).catch((err) => {
        recordDiagnostic('zoom', 'Failed to zoom in', String(err))
      })
      return
    }

    if (key === '-') {
      event.preventDefault()
      void tauriInvoke<number>('zoom_out').then((next) => {
        applyZoom(next)
      }).catch((err) => {
        recordDiagnostic('zoom', 'Failed to zoom out', String(err))
      })
      return
    }

    if (key === '0') {
      event.preventDefault()
      applyZoom(ZOOM_DEFAULT)
      void tauriInvoke<number>('zoom_reset').then(() => {
        applyZoom(ZOOM_DEFAULT)
      }).catch((err) => {
        recordDiagnostic('zoom', 'Failed to reset zoom', String(err))
      })
      return
    }
  })
}
