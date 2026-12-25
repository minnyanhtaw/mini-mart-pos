import { useCallback, useEffect, useState } from 'react'
import { Link, useParams } from 'react-router-dom'
import { Wallet } from 'lucide-react'
import { api } from '@/lib/api'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { RepaymentDialog } from '../components/RepaymentDialog'
import type { Customer } from '../hooks/useCustomers'

type Ledger = {
  id: number
  type: string
  amount: number
  balance_after: number
  note?: string | null
  created_at: string
  user?: { name: string } | null
}
type DueSale = {
  id: number
  invoice_no: string
  grand_total: string
  paid_amount: string
  due_amount: string
  created_at: string
}
type Statement = {
  customer: Customer
  summary: { outstanding_balance: number; due_sales_total: number; total_repaid: number }
  ledgers: Ledger[]
  due_sales: DueSale[]
}

const money = (n: number | string) => Number(n).toLocaleString() + ' ကျပ်'
const typeLabel: Record<string, string> = { sale: 'အကြွေးရောင်း', repayment: 'အကြွေးဆပ်', void: 'ဘောက်ချာပယ်', opening: 'လက်ရှိကျန်ငွေ' }

export function CustomerStatementPage() {
  const { id } = useParams()
  const [data, setData] = useState<Statement | null>(null)
  const [repayOpen, setRepayOpen] = useState(false)
  const load = useCallback(() => { api.get(`/customers/${id}/statement`).then((r) => setData(r.data)) }, [id])
  useEffect(() => { load() }, [load])

  if (!data) return <div className="text-sm text-muted-foreground">ခဏစောင့်ပါ...</div>
  const { customer, summary, ledgers, due_sales } = data

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ဖောက်သည်များ', to: '/customers' }, { label: customer.name }]} />
      <PageHeader title={customer.name} description="အကြွေးမှတ်တမ်း"
        action={summary.outstanding_balance > 0 ? <Button onClick={() => setRepayOpen(true)}><Wallet className="mr-1 size-4" />အကြွေးဆပ်ရန်</Button> : undefined} />
      <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <Card><CardHeader className="pb-2"><CardTitle className="text-sm font-medium text-muted-foreground">လက်ရှိ ကြွေးကျန်ငွေ</CardTitle></CardHeader><CardContent><div className="text-2xl font-semibold text-destructive">{money(summary.outstanding_balance)}</div></CardContent></Card>
        <Card><CardHeader className="pb-2"><CardTitle className="text-sm font-medium text-muted-foreground">စုစုပေါင်း ဆပ်ငွေ</CardTitle></CardHeader><CardContent><div className="text-2xl font-semibold">{money(summary.total_repaid)}</div></CardContent></Card>
        <Card><CardHeader className="pb-2"><CardTitle className="text-sm font-medium text-muted-foreground">ကျန်ဘောက်ချာ စုစုပေါင်း</CardTitle></CardHeader><CardContent><div className="text-2xl font-semibold">{money(summary.due_sales_total)}</div></CardContent></Card>
      </div>
      <Card>
        <CardHeader><CardTitle>အကြွေး ငွေလှုပ်ရှားမှု မှတ်တမ်း</CardTitle></CardHeader>
        <CardContent className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead><tr className="border-b text-left text-muted-foreground"><th className="py-2 pr-3">အချိန်</th><th className="py-2 pr-3">အမျိုးအစား</th><th className="py-2 pr-3">ပမာဏ</th><th className="py-2 pr-3">ကျန်ငွေ</th><th className="py-2 pr-3">မှတ်ချက်</th><th className="py-2">သုံးစွဲသူ</th></tr></thead>
            <tbody>
              {ledgers.length === 0 && <tr><td className="py-8 text-center text-muted-foreground" colSpan={6}>မှတ်တမ်း မရှိသေးပါ</td></tr>}
              {ledgers.map((l) => (
                <tr key={l.id} className="border-b last:border-0">
                  <td className="py-2 pr-3">{new Date(l.created_at).toLocaleString()}</td>
                  <td className="py-2 pr-3">{typeLabel[l.type] ?? l.type}</td>
                  <td className={`py-2 pr-3 font-medium ${Number(l.amount) > 0 ? 'text-destructive' : 'text-emerald-600'}`}>{Number(l.amount) > 0 ? '+' : ''}{money(l.amount)}</td>
                  <td className="py-2 pr-3">{money(l.balance_after)}</td>
                  <td className="py-2 pr-3">{l.note || '-'}</td>
                  <td className="py-2">{l.user?.name || '-'}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </CardContent>
      </Card>
      <Card>
        <CardHeader><CardTitle>မဆပ်ရသေးသော ဘောက်ချာများ</CardTitle></CardHeader>
        <CardContent className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead><tr className="border-b text-left text-muted-foreground"><th className="py-2 pr-3">ဘောက်ချာ</th><th className="py-2 pr-3">စုစုပေါင်း</th><th className="py-2 pr-3">ဆပ်ပြီး</th><th className="py-2 pr-3">ကျန်ငွေ</th><th className="py-2">အချိန်</th></tr></thead>
            <tbody>
              {due_sales.length === 0 && <tr><td className="py-8 text-center text-muted-foreground" colSpan={5}>ကျန်ဘောက်ချာ မရှိပါ</td></tr>}
              {due_sales.map((s) => (
                <tr key={s.id} className="border-b last:border-0">
                  <td className="py-2 pr-3 font-medium text-primary"><Link to={`/sales/${s.id}`} className="hover:underline">{s.invoice_no}</Link></td>
                  <td className="py-2 pr-3">{money(s.grand_total)}</td>
                  <td className="py-2 pr-3">{money(s.paid_amount)}</td>
                  <td className="py-2 pr-3 font-medium text-destructive">{money(s.due_amount)}</td>
                  <td className="py-2">{new Date(s.created_at).toLocaleString()}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </CardContent>
      </Card>
      <RepaymentDialog customer={customer} open={repayOpen} onOpenChange={setRepayOpen} onSuccess={load} />
    </div>
  )
}
