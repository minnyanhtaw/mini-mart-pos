import { useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { toast } from 'sonner'
import { api } from '@/lib/api'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { UserForm } from '../components/UserForm'

export function UserCreatePage() {
  const navigate = useNavigate()
  const [loading, setLoading] = useState(false)
  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'အသုံးပြုသူများ', to: '/users' }, { label: 'အသစ်ထည့်မည်' }]} />
      <PageHeader title="အသုံးပြုသူ အသစ်ထည့်မည်" description="ဝန်ထမ်းအကောင့် ဖန်တီးပါ" />
      <UserForm title="အသုံးပြုသူ အချက်အလက်" submitLabel="သိမ်းမည်" loading={loading} onCancel={() => navigate('/users')} onSubmit={async (v) => {
        setLoading(true)
        try { await api.post('/users', v); toast.success('အသုံးပြုသူ ဖန်တီးပြီးပါပြီ'); navigate('/users') }
        catch (err: any) { toast.error(err.response?.data?.message || 'သိမ်း၍မရပါ') }
        finally { setLoading(false) }
      }} />
    </div>
  )
}
