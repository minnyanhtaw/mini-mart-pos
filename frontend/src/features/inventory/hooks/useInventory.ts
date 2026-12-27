import { useCallback, useEffect, useState } from 'react'
import { useSearchParams } from 'react-router-dom'
import { api } from '@/lib/api'
import { useDebounce } from '@/hooks/useDebounce'
import type { Product } from '@/features/products/hooks/useProducts'

export function useInventory() {
  const [params, setParams] = useSearchParams()
  const [items, setItems] = useState<Product[]>([])
  const [categories, setCategories] = useState<{ id: number; name: string }[]>([])
  const [loading, setLoading] = useState(false)
  const [meta, setMeta] = useState({ current_page: 1, last_page: 1, total: 0 })

  const page = Number(params.get('page') || '1')
  const stockStatus = params.get('stock_status') ?? ''
  const categoryId = params.get('category_id') ?? ''
  const sort = params.get('sort') ?? 'created_at'
  const dir = (params.get('dir') === 'asc' ? 'asc' : 'desc') as 'asc' | 'desc'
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

  useEffect(() => { api.get('/categories', { params: { all: 1 } }).then((r) => setCategories(r.data.data || r.data || [])).catch(() => undefined) }, [])
  useEffect(() => { setSearch(q) }, [q])
  useEffect(() => {
    if (debounced !== q) update({ q: debounced || undefined, page: undefined })
  }, [debounced, q, update])

  const load = useCallback(async () => {
    setLoading(true)
    try {
      const { data } = await api.get('/inventory', {
        params: { search: q || undefined, stock_status: stockStatus || undefined, category_id: categoryId || undefined, sort, dir, page, per_page: 10 },
      })
      setItems(data.data)
      setMeta({ current_page: data.current_page, last_page: data.last_page, total: data.total })
    } finally { setLoading(false) }
  }, [q, stockStatus, categoryId, sort, dir, page])

  useEffect(() => { void load() }, [load])

  const toggleSort = (column: string) => {
    if (sort === column) update({ dir: dir === 'asc' ? 'desc' : 'asc', page: undefined })
    else update({ sort: column, dir: column === 'created_at' ? 'desc' : 'asc', page: undefined })
  }

  return {
    items, categories, loading, search, setSearch,
    stockStatus, setStockStatus: (v: string) => update({ stock_status: v || undefined, page: undefined }),
    categoryId, setCategoryId: (v: string) => update({ category_id: v || undefined, page: undefined }),
    sort, dir, toggleSort,
    page, setPage: (p: number) => update({ page: p > 1 ? String(p) : undefined }),
    meta, load,
  }
}
