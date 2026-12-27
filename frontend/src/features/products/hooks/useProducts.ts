import { useCallback, useEffect, useState } from 'react'
import { useSearchParams } from 'react-router-dom'
import { api } from '@/lib/api'
import { useDebounce } from '@/hooks/useDebounce'

export type Product = {
  id: number; name: string; sku?: string | null; barcode?: string | null; image_url?: string | null; image_path?: string | null
  selling_price: string; purchase_price: string; wholesale_price?: string; stock: string; min_stock: string
  is_active: boolean; category_id?: number | null; unit_id?: number | null
  category?: { id: number; name: string } | null
  unit?: { id: number; name: string; base_value?: number } | null
  product_units?: { id?: number; unit_id: number; conversion_factor: number; purchase_price?: string | number | null; selling_price?: string | number | null; wholesale_price?: string | number | null; barcode?: string | null; unit?: { id: number; name: string } | null }[]
  barcodes?: { id: number; barcode: string; label?: string | null; unit_id?: number | null }[]
}

export const cumulativeConversions = (p: Product): { unit_id: number; factor: number }[] => {
  let factor = 1
  return (p.product_units ?? []).map((u) => {
    factor *= Number(u.conversion_factor || 1)
    return { unit_id: u.unit_id, factor }
  })
}

export const conversionForUnit = (p: Product, unitId?: number | null): number => {
  if (!unitId || unitId === p.unit_id) return 1
  return cumulativeConversions(p).find((u) => u.unit_id === unitId)?.factor ?? 1
}

export const stockBreakdown = (p: Product, stock: number = Number(p.stock ?? 0)): string => {
  const base = Math.max(0, stock)
  const parts = [`${base.toLocaleString()}${p.unit?.name ? ` ${p.unit.name}` : ''}`]
  for (const u of cumulativeConversions(p)) {
    if (u.factor > 1) {
      const unit = p.product_units?.find((row) => row.unit_id === u.unit_id)
      parts.push(`${Math.floor(base / u.factor).toLocaleString()}${unit?.unit?.name ? ` ${unit.unit.name}` : ''}`)
    }
  }
  return parts.join(' = ')
}

export function useProducts() {
  const [params, setParams] = useSearchParams()
  const [items, setItems] = useState<Product[]>([])
  const [loading, setLoading] = useState(false)
  const [meta, setMeta] = useState({ current_page: 1, last_page: 1, total: 0 })
  const [categories, setCategories] = useState<{ id: number; name: string }[]>([])

  const page = Number(params.get('page') || '1')
  const status = params.get('status') ?? ''
  const categoryId = params.get('category_id') ?? ''
  const sort = params.get('sort') ?? 'created_at'
  const dir = (params.get('dir') === 'asc' ? 'asc' : 'desc') as 'asc' | 'desc'
  const q = params.get('q') ?? ''
  const [search, setSearch] = useState(q)
  const debounced = useDebounce(search)

  useEffect(() => { api.get('/categories', { params: { all: 1 } }).then((r) => setCategories(r.data.data || r.data)) }, [])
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
      const { data } = await api.get('/products', {
        params: { search: q || undefined, status: status || undefined, category_id: categoryId || undefined, sort, dir, page, per_page: 10 },
      })
      setItems(data.data)
      setMeta({ current_page: data.current_page, last_page: data.last_page, total: data.total })
    } finally { setLoading(false) }
  }, [q, status, categoryId, sort, dir, page])

  useEffect(() => { void load() }, [load])

  const toggleSort = (column: string) => {
    if (sort === column) update({ dir: dir === 'asc' ? 'desc' : 'asc', page: undefined })
    else update({ sort: column, dir: column === 'created_at' ? 'desc' : 'asc', page: undefined })
  }

  return {
    items, loading, search, setSearch,
    submitSearch: () => update({ q: search || undefined, page: undefined }),
    status, setStatus: (v: string) => update({ status: v || undefined, page: undefined }),
    categoryId, setCategoryId: (v: string) => update({ category_id: v || undefined, page: undefined }),
    sort, dir, toggleSort,
    page, setPage: (p: number) => update({ page: p > 1 ? String(p) : undefined }),
    meta, categories, load,
  }
}
