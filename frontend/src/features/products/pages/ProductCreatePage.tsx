import { useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { toast } from 'sonner'
import { api } from '@/lib/api'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { ProductForm } from '../components/ProductForm'

export function ProductCreatePage() {
  const navigate = useNavigate()
  const [loading, setLoading] = useState(false)
  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ပစ္စည်းများ', to: '/products' }, { label: 'အသစ်ထည့်မည်' }]} />
      <PageHeader title="ပစ္စည်း အသစ်ထည့်မည်" description="ကုန်ပစ္စည်း အချက်အလက်နှင့် စျေးနှုန်း သတ်မှတ်ပါ" />
      <ProductForm title="ပစ္စည်း အချက်အလက်" submitLabel="သိမ်းမည်" loading={loading} onCancel={() => navigate('/products')} onSubmit={async (v) => {
        setLoading(true)
        try { await api.post('/products', v); toast.success('ပစ္စည်း ဖန်တီးပြီးပါပြီ'); navigate('/products') }
        catch (err: any) { toast.error(err.response?.data?.message || 'သိမ်း၍မရပါ') }
        finally { setLoading(false) }
      }} />
    </div>
  )
}
