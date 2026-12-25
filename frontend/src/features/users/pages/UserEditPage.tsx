import { useEffect, useState } from 'react'
import { useNavigate, useParams } from 'react-router-dom'
import { toast } from 'sonner'
import { api } from '@/lib/api'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { UserForm } from '../components/UserForm'
import type { UserItem } from '../hooks/useUsers'

export function UserEditPage() {
  const { id } = useParams()
  const navigate = useNavigate()
  const [item, setItem] = useState<UserItem | null>(null)
  const [loading, setLoading] = useState(false)
  useEffect(() => { api.get(`/users/${id}`).then((r) => setItem(r.data)) }, [id])
  if (!item) return <div className="text-sm text-muted-foreground">ခဏစောင့်ပါ...</div>
  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'အသုံးပြုသူများ', to: '/users' }, { label: 'ပြင်ဆင်မည်' }]} />
      <PageHeader title="အသုံးပြုသူ ပြင်ဆင်မည်" description={item.name} />
      <UserForm initial={item} title="အသုံးပြုသူ အချက်အလက်" submitLabel="အပ်ဒိတ်လုပ်မည်" loading={loading} onCancel={() => navigate('/users')} onSubmit={async (v) => {
        setLoading(true)
        try { await api.put(`/users/${id}`, v); toast.success('အသုံးပြုသူ အပ်ဒိတ်လုပ်ပြီးပါပြီ'); navigate('/users') }
        catch (err: any) { toast.error(err.response?.data?.message || 'သိမ်း၍မရပါ') }
        finally { setLoading(false) }
      }} />
    </div>
  )
}
