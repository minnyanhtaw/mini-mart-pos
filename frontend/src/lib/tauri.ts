type TauriInvoke = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>

function getInvoke(): TauriInvoke | null {
  const w = window as unknown as { __TAURI_INTERNALS__?: { invoke?: TauriInvoke } }
  return typeof w.__TAURI_INTERNALS__?.invoke === 'function' ? w.__TAURI_INTERNALS__.invoke : null
}

export function isTauri(): boolean {
  return getInvoke() !== null
}

export async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const invoke = getInvoke()
  if (!invoke) throw new Error('Tauri runtime not available')
  return invoke<T>(cmd, args)
}

export type DesktopBootstrap = {
  apiBaseUrl: string
  platform: string
}
