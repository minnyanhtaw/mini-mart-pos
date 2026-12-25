import { useEffect, useState } from 'react'
import { useNavigate, useParams } from 'react-router-dom'
import { toast } from 'sonner'
import { api } from '@/lib/api'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { CustomerForm } from '../components/CustomerForm'
import type { Customer } from '../hooks/useCustomers'

export function CustomerEditPage() {
  const { id } = useParams()
  const navigate = useNavigate()
  const [item, setItem] = useState<Customer | null>(null)
  const [loading, setLoading] = useState(false)
  useEffect(() => { api.get(`/customers/${id}`).then((r) => setItem(r.data)) }, [id])
  if (!item) return <div className="text-sm text-muted-foreground">ခဏစောင့်ပါ...</div>
  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ဖောက်သည်များ', to: '/customers' }, { label: 'ပြင်ဆင်မည်' }]} />
      <PageHeader title="ဖောက်သည် ပြင်ဆင်မည်" description={item.name} />
      <CustomerForm initial={item} title="ဖောက်သည် အချက်အလက်" submitLabel="အပ်ဒိတ်လုပ်မည်" loading={loading} onCancel={() => navigate('/customers')} onSubmit={async (v) => {
        setLoading(true)
        try { await api.put(`/customers/${id}`, v); toast.success('ဖောက်သည် အပ်ဒိတ်လုပ်ပြီးပါပြီ'); navigate('/customers') }
        catch (err: any) { toast.error(err.response?.data?.message || 'သိမ်း၍မရပါ') }
        finally { setLoading(false) }
      }} />
    </div>
  )
}
