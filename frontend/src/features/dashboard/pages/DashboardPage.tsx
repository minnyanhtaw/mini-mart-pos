import { useEffect, useState } from 'react'
import { Area, AreaChart, CartesianGrid, XAxis, YAxis } from 'recharts'
import { api } from '@/lib/api'
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { ChartContainer, ChartTooltip, ChartTooltipContent, type ChartConfig } from '@/components/ui/chart'
import { SearchableSelect } from '@/components/ui/searchable-select'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { Link } from 'react-router-dom'
import { paymentStatusLabel } from '@/features/sales/hooks/useSales'

type Dashboard = {
  stats: { today_sales: number; today_profit: number; total_revenue: number; total_products: number; low_stock_products: number; out_of_stock_products: number; total_customers: number; total_receivables: number; due_customers_count: number }
  recent_sales: { id: number; invoice_no: string; grand_total: string; payment_status: string; status: string; created_at: string; customer?: { name: string } | null }[]
  best_selling: { qty: string; total: string; product?: { name: string } | null }[]
  sales_chart: { date: string; label: string; total: number }[]
}

const money = (n: number | string) => Number(n).toLocaleString() + ' ကျပ်'

const dailyConfig: ChartConfig = {
  sales: { label: 'ရောင်းအား', color: 'var(--color-chart-1)' },
}

export function DashboardPage() {
  const [data, setData] = useState<Dashboard | null>(null)
  const [dailyPeriod, setDailyPeriod] = useState<'week' | 'month'>('month')
  useEffect(() => { api.get('/dashboard').then((r) => setData(r.data)) }, [])

  if (!data) return <div className="text-sm text-muted-foreground">ခဏစောင့်ပါ...</div>
  const s = data.stats
  const dailyChart = data.sales_chart
    .slice(dailyPeriod === 'week' ? -7 : -30)
    .map((d) => ({ date: d.label, sales: Number(d.total) }))
  const cards = [
    ['ယနေ့ ရောင်းအား', money(s.today_sales)],
    ['ယနေ့ အမြတ်', money(s.today_profit)],
    ['စုစုပေါင်း ဝင်ငွေ', money(s.total_revenue)],
    ['ပစ္စည်းအမျိုးအစား', String(s.total_products)],
    ['လက်ကျန်နည်း', String(s.low_stock_products)],
    ['လက်ကျန်ကုန်', String(s.out_of_stock_products)],
    ['အကြွေး ကျန်ငွေ', money(s.total_receivables)],
    ['အကြွေးကျန် ဖောက်သည်', String(s.due_customers_count)],
  ]

  return (
    <div className="space-y-6">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ' }]} />
      <PageHeader title="ပင်မစာမျက်နှာ" description="ဆိုင်လုပ်ငန်း အခြေအနေ အကျဉ်းချုပ်" />
      <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        {cards.map(([label, value]) => (
          <Card key={label}><CardHeader className="pb-2"><CardTitle className="text-sm font-medium text-muted-foreground">{label}</CardTitle></CardHeader><CardContent><div className="text-2xl font-semibold">{value}</div></CardContent></Card>
        ))}
      </div>
      <Card>
        <CardHeader>
          <CardTitle>နေ့စဉ် ရောင်းအား</CardTitle>
          <CardDescription>ရက်စွဲအလိုက် ရောင်းအား ပြောင်းလဲမှု</CardDescription>
          <CardAction>
            <SearchableSelect
              className="w-32"
              value={dailyPeriod}
              onChange={(v) => setDailyPeriod(v as 'week' | 'month')}
              options={[{ value: 'month', label: '၁ လ' }, { value: 'week', label: '၁ ပတ်' }]}
            />
          </CardAction>
        </CardHeader>
        <CardContent>
          <ChartContainer config={dailyConfig} className="h-72 w-full">
            <AreaChart data={dailyChart} margin={{ top: 12, right: 16, left: 8, bottom: 0 }}>
              <CartesianGrid vertical={false} />
              <XAxis dataKey="date" tickLine={false} axisLine={false} tickMargin={8} minTickGap={16} />
              <YAxis tickLine={false} axisLine={false} tickMargin={8} width={72} tickFormatter={(v) => Number(v).toLocaleString()} />
              <ChartTooltip content={<ChartTooltipContent formatter={(value) => money(Number(value ?? 0))} />} />
              <Area type="monotone" dataKey="sales" stroke="var(--color-sales)" fill="var(--color-sales)" fillOpacity={0.2} strokeWidth={2} />
            </AreaChart>
          </ChartContainer>
        </CardContent>
      </Card>
      <Card>
        <CardHeader><CardTitle>အရောင်းရဆုံး ပစ္စည်းများ</CardTitle></CardHeader>
        <CardContent className="space-y-2">
          {data.best_selling.length === 0 && <div className="text-sm text-muted-foreground">ရောင်းအား မရှိသေးပါ</div>}
          {data.best_selling.map((r, i) => (
            <div key={i} className="flex justify-between text-sm border-b last:border-0 py-1"><span>{r.product?.name ?? 'မသိ'}</span><span className="text-muted-foreground">{Number(r.qty).toLocaleString()} ခု</span></div>
          ))}
        </CardContent>
      </Card>
      <Card>
        <CardHeader><CardTitle>နောက်ဆုံး ရောင်းအားများ</CardTitle></CardHeader>
        <CardContent className="overflow-x-auto">
          <table className="w-full text-sm"><thead><tr className="border-b text-left text-muted-foreground"><th className="py-2 pr-3">ဘောက်ချာ</th><th className="py-2 pr-3">ဖောက်သည်</th><th className="py-2 pr-3">စုစုပေါင်း</th><th className="py-2 pr-3">ငွေပေးချေမှု</th><th className="py-2">အချိန်</th></tr></thead>
            <tbody>
              {data.recent_sales.length === 0 && <tr><td className="py-8 text-center text-muted-foreground" colSpan={5}>ရောင်းအား မရှိသေးပါ</td></tr>}
              {data.recent_sales.map((s) => (
                <tr key={s.id} className="border-b last:border-0"><td className="py-2 pr-3 font-medium"><Link to={`/sales/${s.id}`} className="text-primary hover:underline">{s.invoice_no}</Link></td><td className="py-2 pr-3">{s.customer?.name ?? 'လျှောက်လာဖောက်သည်'}</td><td className="py-2 pr-3">{money(s.grand_total)}</td><td className="py-2 pr-3">{paymentStatusLabel(s.payment_status)}</td><td className="py-2">{new Date(s.created_at).toLocaleString()}</td></tr>
              ))}
            </tbody>
          </table>
        </CardContent>
      </Card>
    </div>
  )
}
