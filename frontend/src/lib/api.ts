import axios from 'axios'
import { isTauri, tauriInvoke, type DesktopBootstrap } from './tauri'

export const api = axios.create({
  baseURL: window.desktop?.apiUrl || import.meta.env.VITE_API_URL || '/api/v1',
  headers: { Accept: 'application/json' },
})

export async function initDesktopApi(): Promise<void> {
  if (window.desktop?.apiUrl) {
    api.defaults.baseURL = window.desktop.apiUrl
    return
  }
  if (isTauri()) {
    const config = await tauriInvoke<DesktopBootstrap>('desktop_bootstrap')
    api.defaults.baseURL = config.apiBaseUrl
  }
}

api.interceptors.request.use((config) => {
  const token = localStorage.getItem('token')
  if (token) config.headers.Authorization = `Bearer ${token}`
  return config
})

api.interceptors.response.use(
  (r) => r,
  (err) => {
    if (err.response?.status === 401) {
      localStorage.removeItem('token')
      localStorage.removeItem('user')
      if (window.location.protocol === 'file:' || window.location.protocol === 'tauri:') window.location.hash = '#/login'
      else if (window.location.pathname !== '/login') window.location.href = '/login'
    }
    return Promise.reject(err)
  },
)
