import { useCallback, useEffect, useState } from 'react'
import { useSearchParams } from 'react-router-dom'
import { api } from '@/lib/api'
import { useDebounce } from '@/hooks/useDebounce'

export type Category = { id: number; name: string; description?: string | null; is_active: boolean; products_count?: number }

export function useCategories() {
  const [params, setParams] = useSearchParams()
  const [items, setItems] = useState<Category[]>([])
  const [loading, setLoading] = useState(false)
  const [meta, setMeta] = useState({ current_page: 1, last_page: 1, total: 0 })

  const page = Number(params.get('page') || '1')
  const status = params.get('is_active') ?? ''
  const sort = params.get('sort') ?? 'name'
  const dir = (params.get('dir') === 'desc' ? 'desc' : 'asc') as 'asc' | 'desc'
  const q = params.get('q') ?? ''
  const [search, setSearch] = useState(q)
  const debounced = useDebounce(search)

  useEffect(() => { setSearch(q) }, [q])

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

  useEffect(() => {
    if (debounced !== q) update({ q: debounced || undefined, page: undefined })
  }, [debounced, q, update])

  const load = useCallback(async () => {
    setLoading(true)
    try {
      const { data } = await api.get('/categories', {
        params: { search: q || undefined, is_active: status || undefined, sort, dir, page, per_page: 10 },
      })
      setItems(data.data)
      setMeta({ current_page: data.current_page, last_page: data.last_page, total: data.total })
    } finally {
      setLoading(false)
    }
  }, [q, status, sort, dir, page])

  useEffect(() => { void load() }, [load])

  const toggleSort = (column: string) => {
    if (sort === column) update({ dir: dir === 'asc' ? 'desc' : 'asc', page: undefined })
    else update({ sort: column, dir: 'asc', page: undefined })
  }

  return {
    items, loading, search, setSearch,
    submitSearch: () => update({ q: search || undefined, page: undefined }),
    status, setStatus: (v: string) => update({ is_active: v || undefined, page: undefined }),
    sort, dir, toggleSort,
    page, setPage: (p: number) => update({ page: p > 1 ? String(p) : undefined }),
    meta, load,
  }
}
