import axios, { type AxiosError } from 'axios'
import { getStoredToken } from './auth'
import { isDesktopShell, isTauri, recordDiagnostic, tauriInvoke, type DesktopBootstrap } from './tauri'

export const api = axios.create({
  baseURL: window.desktop?.apiUrl || import.meta.env.VITE_API_URL || '/api/v1',
  headers: { Accept: 'application/json' },
})

export function resolveImageUrl(imagePath?: string | null): string {
  if (!imagePath) return ''
  if (imagePath.startsWith('http') || imagePath.startsWith('blob:') || imagePath.startsWith('data:')) return imagePath
  const base = api.defaults.baseURL || ''
  const origin = base.replace(/\/api\/v1\/?$/, '')
  return origin + '/storage/' + imagePath.replace(/^\/+/, '')
}

export function productImageUrl(p: { image_url?: string | null; image_path?: string | null }): string {
  if (isDesktopShell()) return resolveImageUrl(p.image_path)
  return p.image_url || resolveImageUrl(p.image_path)
}

export async function initDesktopApi(): Promise<void> {
  if (window.desktop?.apiUrl) {
    api.defaults.baseURL = window.desktop.apiUrl
    return
  }
  if (isTauri()) {
    const config = await tauriInvoke<DesktopBootstrap & { api_base_url?: string }>('desktop_bootstrap')
    const baseUrl = config?.apiBaseUrl ?? config?.api_base_url
    if (typeof baseUrl !== 'string' || !baseUrl.startsWith('http://127.0.0.1:')) {
      throw new Error(`Invalid desktop API bootstrap: ${JSON.stringify(config)}`)
    }
    api.defaults.baseURL = baseUrl
  }
}

api.interceptors.request.use((config) => {
  const token = getStoredToken()
  if (token) config.headers.Authorization = `Bearer ${token}`
  return config
})

function isApiRoute(url?: string): boolean {
  return !!url && (url.includes('/api/v1') || (api.defaults.baseURL || '').includes('/api/v1'))
}

api.interceptors.response.use(
  (response) => {
    const contentType = String(response.headers?.['content-type'] || '')
    const url = response.config?.url || ''
    if (isApiRoute(url) && (contentType.includes('text/html') || typeof response.data === 'string')) {
      const snippet = String(response.data).slice(0, 200)
      const message = `Invalid API response from ${url}: expected JSON, received ${contentType || 'text'} (${snippet})`
      recordDiagnostic('api-contract', message, `baseURL=${api.defaults.baseURL}`)
      throw Object.assign(new Error(message), { config: response.config, response, isAxiosError: true })
    }
    return response
  },
  (err: AxiosError<{ message?: string }>) => {
    const method = err.config?.method?.toUpperCase() || 'UNKNOWN'
    const url = err.config?.url || ''
    const status = err.response?.status
    const detail = err.response?.data?.message || err.message || 'Unknown API error'
    if (status === 401) {
      localStorage.removeItem('token')
      localStorage.removeItem('user')
      if (isDesktopShell()) window.location.hash = '#/login'
      else if (window.location.pathname !== '/login') window.location.href = '/login'
    }
    if (isApiRoute(url) || !status) {
      recordDiagnostic('api-error', `${method} ${url} failed${status ? ` (HTTP ${status})` : ''}: ${detail}`, `baseURL=${api.defaults.baseURL}`)
    }
    return Promise.reject(err)
  },
)
