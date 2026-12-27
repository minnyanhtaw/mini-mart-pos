type TauriInvoke = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>

type DiagnosticEntry = {
  at: string
  category: string
  message: string
  details?: string
}

declare global {
  interface Window {
    __MINI_MART_DIAGNOSTICS__?: DiagnosticEntry[]
  }
}

function getInvoke(): TauriInvoke | null {
  const w = window as unknown as { __TAURI_INTERNALS__?: { invoke?: TauriInvoke } }
  return typeof w.__TAURI_INTERNALS__?.invoke === 'function' ? w.__TAURI_INTERNALS__.invoke : null
}

export function isTauri(): boolean {
  return getInvoke() !== null
}

export function isDesktopShell(): boolean {
  if (typeof window === 'undefined') return false
  const { protocol, hostname } = window.location
  return protocol === 'file:' || protocol === 'tauri:' || hostname === 'tauri.localhost'
}

export function isAndroid(): boolean {
  if (typeof navigator === 'undefined') return false
  return /android/i.test(navigator.userAgent)
}

export function isDesktopTauri(): boolean {
  return isTauri() && !isAndroid()
}


export async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const invoke = getInvoke()
  if (!invoke) throw new Error('Tauri runtime not available')
  return invoke<T>(cmd, args)
}

export function recordDiagnostic(category: string, message: string, details?: string): void {
  const entry: DiagnosticEntry = { at: new Date().toISOString(), category, message, details }
  const list = (window.__MINI_MART_DIAGNOSTICS__ ||= [])
  list.push(entry)
  if (list.length > 100) list.shift()
  const suffix = details ? ` | ${details}` : ''
  console.error(`[MiniMartDiagnostics] [${category}] ${message}${suffix}`)
  if (isTauri()) {
    void tauriInvoke('log_diagnostic', { level: category, message, details: details ?? null }).catch((err: unknown) => {
      console.warn('[MiniMartDiagnostics] Failed to write desktop diagnostics.log', err)
    })
  }
}

export type DesktopBootstrap = {
  apiBaseUrl: string
  platform: string
  diagnosticsPath?: string
}
