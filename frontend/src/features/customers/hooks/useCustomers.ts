import { useCallback, useEffect, useState } from 'react'
import { useSearchParams } from 'react-router-dom'
import { api } from '@/lib/api'
import { useDebounce } from '@/hooks/useDebounce'

export type Customer = {
  id: number
  name: string
  phone?: string | null
  email?: string | null
  address?: string | null
  loyalty_points: string
  discount_percent: string
  credit_limit: string
  outstanding_balance: string
  created_at?: string
}

export function useCustomers() {
  const [params, setParams] = useSearchParams()
  const [items, setItems] = useState<Customer[]>([])
  const [loading, setLoading] = useState(false)
  const [meta, setMeta] = useState({ current_page: 1, last_page: 1, total: 0 })

  const page = Number(params.get('page') || '1')
  const sort = params.get('sort') ?? 'created_at'
  const dir = (params.get('dir') === 'asc' ? 'asc' : 'desc') as 'asc' | 'desc'
  const q = params.get('q') ?? ''
  const creditStatus = params.get('credit_status') ?? ''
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
      const { data } = await api.get('/customers', {
        params: { search: q || undefined, credit_status: creditStatus || undefined, sort, dir, page, per_page: 10 },
      })
      setItems(data.data)
      setMeta({ current_page: data.current_page, last_page: data.last_page, total: data.total })
    } finally { setLoading(false) }
  }, [q, creditStatus, sort, dir, page])

  useEffect(() => { void load() }, [load])

  const toggleSort = (column: string) => {
    if (sort === column) update({ dir: dir === 'asc' ? 'desc' : 'asc', page: undefined })
    else update({ sort: column, dir: column === 'created_at' ? 'desc' : 'asc', page: undefined })
  }

  return {
    items, loading, search, setSearch,
    sort, dir, toggleSort,
    page, setPage: (p: number) => update({ page: p > 1 ? String(p) : undefined }),
    meta, load, creditStatus, setCreditStatus: (v: string) => update({ credit_status: v || undefined, page: undefined }),
  }
}
