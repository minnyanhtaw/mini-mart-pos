import { useEffect, useState } from 'react'
import { useNavigate, useParams } from 'react-router-dom'
import { toast } from 'sonner'
import { api } from '@/lib/api'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { ProductForm } from '../components/ProductForm'
import type { Product } from '../hooks/useProducts'

export function ProductEditPage() {
  const { id } = useParams()
  const navigate = useNavigate()
  const [item, setItem] = useState<Product | null>(null)
  const [loading, setLoading] = useState(false)
  useEffect(() => { api.get(`/products/${id}`).then((r) => setItem(r.data)) }, [id])
  if (!item) return <div className="text-sm text-muted-foreground">ခဏစောင့်ပါ...</div>
  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ပစ္စည်းများ', to: '/products' }, { label: 'ပြင်ဆင်မည်' }]} />
      <PageHeader title="ပစ္စည်း ပြင်ဆင်မည်" description={item.name} />
      <ProductForm initial={item} title="ပစ္စည်း အချက်အလက်" submitLabel="အပ်ဒိတ်လုပ်မည်" loading={loading} onCancel={() => navigate('/products')} onSubmit={async (v) => {
        setLoading(true)
        try {
          if (v instanceof FormData) { v.append('_method', 'PUT'); await api.post(`/products/${id}`, v) }
          else { await api.put(`/products/${id}`, v) }
          toast.success('ပစ္စည်း အပ်ဒိတ်လုပ်ပြီးပါပြီ'); navigate('/products')
        }
        catch (err: any) { toast.error(err.response?.data?.message || 'သိမ်း၍မရပါ') }
        finally { setLoading(false) }
      }} />
    </div>
  )
}
