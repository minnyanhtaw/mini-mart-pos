import { useCallback, useEffect, useState } from 'react'
import { useSearchParams } from 'react-router-dom'
import { api } from '@/lib/api'
import { useDebounce } from '@/hooks/useDebounce'

export type PermissionItem = {
  id: number
  name: string
  slug: string
  group: string
}

export type UserItem = {
  id: number
  name: string
  email: string
  phone?: string | null
  is_active: boolean
  permissions: PermissionItem[]
  created_at: string
}

export function useUsers() {
  const [params, setParams] = useSearchParams()
  const [items, setItems] = useState<UserItem[]>([])
  const [loading, setLoading] = useState(false)
  const [meta, setMeta] = useState({ current_page: 1, last_page: 1, total: 0 })

  const page = Number(params.get('page') || '1')
  const q = params.get('q') ?? ''
  const [search, setSearch] = useState(q)
  const debounced = useDebounce(search)

  const update = useCallback((patch: Record<string, string | undefined>) => {
    setParams((prev) => {
      const next = new URLSearchParams(prev)
      for (const [k, v] of Object.entries(patch)) {
        if (!v) next.delete(k)
        else next.set(k, v)
      }
      return next
    })
  }, [setParams])

  useEffect(() => { setSearch(q) }, [q])
  useEffect(() => {
    if (debounced !== q) update({ q: debounced || undefined, page: undefined })
  }, [debounced, q, update])

  const load = useCallback(async () => {
    setLoading(true)
    try {
      const { data } = await api.get('/users', {
        params: { search: q || undefined, page, per_page: 10 },
      })
      setItems(data.data)
      setMeta({ current_page: data.current_page, last_page: data.last_page, total: data.total })
    } finally { setLoading(false) }
  }, [q, page])

  useEffect(() => { void load() }, [load])

  return {
    items, loading, search, setSearch,
    page, setPage: (p: number) => update({ page: p > 1 ? String(p) : undefined }),
    meta, load,
  }
}
