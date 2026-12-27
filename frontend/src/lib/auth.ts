export type AuthUser = {
  id: number
  name: string
  email: string
  permissions: string[]
}

export function getStoredToken(): string | null {
  const token = localStorage.getItem('token')
  if (!token || token === 'undefined' || token === 'null') return null
  return token
}

export function getStoredUser(): AuthUser | null {
  const raw = localStorage.getItem('user')
  if (!raw || raw === 'undefined' || raw === 'null') return null
  try {
    const parsed = JSON.parse(raw)
    if (!parsed || typeof parsed !== 'object' || typeof parsed.name !== 'string') return null
    return parsed as AuthUser
  } catch {
    return null
  }
}

export function hasStoredSession(): boolean {
  return getStoredToken() !== null && getStoredUser() !== null
}

export function setSession(token: unknown, user: unknown): void {
  if (typeof token !== 'string' || !token || token === 'undefined') {
    throw new Error('Invalid authentication token in login response')
  }
  if (!user || typeof user !== 'object' || typeof (user as AuthUser).name !== 'string') {
    throw new Error('Invalid user data in login response')
  }
  localStorage.setItem('token', token)
  localStorage.setItem('user', JSON.stringify(user))
}

export function clearSession() {
  localStorage.removeItem('token')
  localStorage.removeItem('user')
}
