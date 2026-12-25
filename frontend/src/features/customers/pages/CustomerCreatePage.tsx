import { useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { toast } from 'sonner'
import { api } from '@/lib/api'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { CustomerForm } from '../components/CustomerForm'

export function CustomerCreatePage() {
  const navigate = useNavigate()
  const [loading, setLoading] = useState(false)
  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ဖောက်သည်များ', to: '/customers' }, { label: 'အသစ်ထည့်မည်' }]} />
      <PageHeader title="ဖောက်သည် အသစ်ထည့်မည်" description="ဖောက်သည် အချက်အလက် ထည့်သွင်းပါ" />
      <CustomerForm title="ဖောက်သည် အချက်အလက်" submitLabel="သိမ်းမည်" loading={loading} onCancel={() => navigate('/customers')} onSubmit={async (v) => {
        setLoading(true)
        try { await api.post('/customers', v); toast.success('ဖောက်သည် ဖန်တီးပြီးပါပြီ'); navigate('/customers') }
        catch (err: any) { toast.error(err.response?.data?.message || 'သိမ်း၍မရပါ') }
        finally { setLoading(false) }
      }} />
    </div>
  )
}
