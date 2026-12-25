export type ThemeMode = 'light' | 'dark' | 'system'

const KEY = 'theme-mode'

export function getTheme(): ThemeMode {
  const stored = localStorage.getItem(KEY)
  if (stored === 'light' || stored === 'dark' || stored === 'system') return stored
  return 'dark'
}

export function resolveTheme(mode: ThemeMode): 'light' | 'dark' {
  if (mode === 'system') return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'
  return mode
}

export function applyTheme(mode: ThemeMode) {
  const dark = resolveTheme(mode) === 'dark'
  document.documentElement.classList.toggle('dark', dark)
  localStorage.setItem(KEY, mode)
}

export function initTheme() {
  applyTheme(getTheme())
  window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
    if (getTheme() === 'system') {
      applyTheme('system')
    }
  })
}
