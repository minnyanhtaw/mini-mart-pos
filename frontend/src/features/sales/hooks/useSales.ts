import { useCallback, useEffect, useState } from 'react'
import { useSearchParams } from 'react-router-dom'
import { api } from '@/lib/api'
import { useDebounce } from '@/hooks/useDebounce'

export type SaleItem = {
  id: number
  product_id: number
  unit_id?: number | null
  quantity: string
  unit_price: string
  cost_price: string
  discount_amount: string
  line_total: string
  product?: { id: number; name: string; sku?: string | null; barcode?: string | null; image_path?: string | null } | null
  unit?: { id: number; name: string } | null
}

export type SalePayment = {
  id: number
  amount: string
  method: string
  type?: string
  reference?: string | null
  created_at: string
  user?: { id: number; name: string } | null
}

export type Sale = {
  id: number
  invoice_no: string
  customer_id?: number | null
  user_id: number
  status: string
  sale_type?: string
  subtotal: string
  discount_amount: string
  grand_total: string
  paid_amount: string
  due_amount: string
  change_amount: string
  payment_status: string
  note?: string | null
  created_at: string
  customer?: { id: number; name: string; phone?: string | null; outstanding_balance?: string } | null
  user?: { id: number; name: string } | null
  items?: SaleItem[]
  payments?: SalePayment[]
  items_count?: number
}

export const paymentStatusLabel = (v: string) => (v === 'paid' ? 'ပေးဆပ်ပြီး' : 'ကျန်ငွေရှိ')
export const paymentMethodLabel = (v: string) => ({ cash: 'Cash', card: 'Card', transfer: 'Transfer', credit: 'Credit' }[v] ?? v)
export const paymentMethods = [
  { value: 'cash', label: 'Cash' },
  { value: 'card', label: 'Card' },
  { value: 'transfer', label: 'Transfer' },
]

export function useSales() {
  const [params, setParams] = useSearchParams()
  const [items, setItems] = useState<Sale[]>([])
  const [loading, setLoading] = useState(false)
  const [meta, setMeta] = useState({ current_page: 1, last_page: 1, total: 0 })

  const page = Number(params.get('page') || '1')
  const paymentStatus = params.get('payment_status') ?? ''
  const saleType = params.get('sale_type') ?? ''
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

  useEffect(() => { setSearch(q) }, [q])
  useEffect(() => {
    if (debounced !== q) update({ q: debounced || undefined, page: undefined })
  }, [debounced, q, update])

  const load = useCallback(async () => {
    setLoading(true)
    try {
      const { data } = await api.get('/sales', {
        params: { search: q || undefined, payment_status: paymentStatus || undefined, sale_type: saleType || undefined, sort, dir, page, per_page: 10 },
      })
      setItems(data.data)
      setMeta({ current_page: data.current_page, last_page: data.last_page, total: data.total })
    } finally { setLoading(false) }
  }, [q, paymentStatus, saleType, sort, dir, page])

  useEffect(() => { void load() }, [load])

  const toggleSort = (column: string) => {
    if (sort === column) update({ dir: dir === 'asc' ? 'desc' : 'asc', page: undefined })
    else update({ sort: column, dir: column === 'created_at' ? 'desc' : 'asc', page: undefined })
  }

  return {
    items, loading, search, setSearch,
    paymentStatus, setPaymentStatus: (v: string) => update({ payment_status: v || undefined, page: undefined }),
    saleType, setSaleType: (v: string) => update({ sale_type: v || undefined, page: undefined }),
    sort, dir, toggleSort,
    page, setPage: (p: number) => update({ page: p > 1 ? String(p) : undefined }),
    meta, load,
  }
}
