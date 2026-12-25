import { useCallback, useEffect, useState } from 'react'
import { useSearchParams } from 'react-router-dom'
import { api } from '@/lib/api'

export type StockMovement = {
  id: number
  product_id: number
  user_id?: number | null
  type: string
  quantity: string
  unit_cost: string
  note?: string | null
  created_at: string
  product?: { id: number; name: string; sku?: string | null } | null
  user?: { id: number; name: string } | null
}

export const movementTypeLabel = (v: string) => ({
  sale: 'ရောင်းချ',
  return: 'ပြန်ရ',
  in: 'ဝင်ရောက်',
  out: 'ထွက်ရှိ',
  opening: 'စတင်လက်ကျန်',
}[v] ?? v)

export function useStockMovements() {
  const [params, setParams] = useSearchParams()
  const [items, setItems] = useState<StockMovement[]>([])
  const [loading, setLoading] = useState(false)
  const [meta, setMeta] = useState({ current_page: 1, last_page: 1, total: 0 })

  const page = Number(params.get('page') || '1')
  const type = params.get('type') ?? ''

  const load = useCallback(async () => {
    setLoading(true)
    try {
      const { data } = await api.get('/stock-movements', {
        params: { type: type || undefined, page, per_page: 10 },
      })
      setItems(data.data)
      setMeta({ current_page: data.current_page, last_page: data.last_page, total: data.total })
    } finally { setLoading(false) }
  }, [type, page])

  useEffect(() => { void load() }, [load])

  const setType = (v: string) => {
    setParams((prev) => {
      const next = new URLSearchParams(prev)
      if (v) next.set('type', v)
      else next.delete('type')
      next.delete('page')
      return next
    })
  }

  return {
    items, loading, type, setType,
    page, setPage: (p: number) => {
      setParams((prev) => {
        const next = new URLSearchParams(prev)
        if (p > 1) next.set('page', String(p))
        else next.delete('page')
        return next
      })
    },
    meta, load,
  }
}
