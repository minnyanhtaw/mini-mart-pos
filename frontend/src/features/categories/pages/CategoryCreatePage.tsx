import { useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { toast } from 'sonner'
import { api } from '@/lib/api'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { CategoryForm } from '../components/CategoryForm'

export function CategoryCreatePage() {
  const navigate = useNavigate()
  const [loading, setLoading] = useState(false)

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'အမျိုးအစားများ', to: '/categories' }, { label: 'အသစ်ထည့်မည်' }]} />
      <PageHeader title="အမျိုးအစား အသစ်ထည့်မည်" description="ကုန်ပစ္စည်း အမျိုးအစားအသစ် ဖန်တီးပါ" />
      <CategoryForm
        title="အမျိုးအစား အချက်အလက်"
        submitLabel="သိမ်းမည်"
        loading={loading}
        onCancel={() => navigate('/categories')}
        onSubmit={async (v) => {
          setLoading(true)
          try {
            await api.post('/categories', v)
            toast.success('အမျိုးအစား ဖန်တီးပြီးပါပြီ')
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
