import { useEffect, useState } from 'react'
import { useNavigate, useParams } from 'react-router-dom'
import { toast } from 'sonner'
import { api } from '@/lib/api'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { CategoryForm } from '../components/CategoryForm'
import type { Category } from '../hooks/useCategories'

export function CategoryEditPage() {
  const { id } = useParams()
  const navigate = useNavigate()
  const [item, setItem] = useState<Category | null>(null)
  const [loading, setLoading] = useState(false)

  useEffect(() => { api.get(`/categories/${id}`).then((r) => setItem(r.data)) }, [id])

  if (!item) return <div className="text-sm text-muted-foreground">ခဏစောင့်ပါ...</div>

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'အမျိုးအစားများ', to: '/categories' }, { label: 'ပြင်ဆင်မည်' }]} />
      <PageHeader title="အမျိုးအစား ပြင်ဆင်မည်" description={item.name} />
      <CategoryForm
        initial={item}
        title="အမျိုးအစား အချက်အလက်"
        submitLabel="အပ်ဒိတ်လုပ်မည်"
        loading={loading}
        onCancel={() => navigate('/categories')}
        onSubmit={async (v) => {
          setLoading(true)
          try {
            await api.put(`/categories/${id}`, v)
            toast.success('အမျိုးအစား အပ်ဒိတ်လုပ်ပြီးပါပြီ')
            navigate('/categories')
          } catch (err: any) {
            toast.error(err.response?.data?.message || 'သိမ်း၍မရပါ')
          } finally {
            setLoading(false)
          }
        }}
      />
    </div>
  )
}
