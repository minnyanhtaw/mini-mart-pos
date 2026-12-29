import { useEffect, useState } from 'react'
import { Link, useSearchParams } from 'react-router-dom'
import { Area, AreaChart, Bar, BarChart, CartesianGrid, XAxis, YAxis } from 'recharts'
import { api } from '@/lib/api'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { ChartContainer, ChartTooltip, ChartTooltipContent, type ChartConfig } from '@/components/ui/chart'
import { SearchableSelect } from '@/components/ui/searchable-select'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { formatMmk } from '@/lib/money'

type Report = {
  from: string
  to: string
  sales_total: number
  total_discount: number
  cogs: string | number
  gross_profit: string | number
  inventory_value?: string | number
  sale_count: number
  average_sale: number
  payment_breakdown: Record<string, string | number>
  credit_extended: number
  collections_total: number
  receivables_total: number
  top_debtors: { id: number; name: string; phone?: string | null; outstanding_balance: string; credit_limit: string }[]
  top_products: { product_id: number; qty: string; total: string; product?: { name: string; sku?: string | null } | null }[]
  daily_sales: { date: string; total: string; count: number }[]
  low_stock: { id: number; name: string; stock: string; min_stock: string; unit?: { name: string } | null }[]
}

const money = (n: number | string | null | undefined) => formatMmk(n) + ' ကျပ်'

const dailyConfig: ChartConfig = {
  sales: { label: 'ရောင်းအား', color: 'var(--color-chart-1)' },
}

const productsConfig: ChartConfig = {
  qty: { label: 'အရောင်းအရေအတွက်', color: 'var(--color-chart-5)' },
}

export function ReportsPage() {
  const [params, setParams] = useSearchParams()
  const [data, setData] = useState<Report | null>(null)
  const [dailyPeriod, setDailyPeriod] = useState<'week' | 'month'>('month')
  const from = params.get('from') ?? ''
  const to = params.get('to') ?? ''

  useEffect(() => {
    api.get('/reports/summary', { params: { from: from || undefined, to: to || undefined } }).then((r) => setData(r.data))
  }, [from, to])

  const setRange = (k: string, v: string) => {
    setParams((prev) => {
      const next = new URLSearchParams(prev)
      if (v) next.set(k, v)
      else next.delete(k)
      return next
    })
  }

  if (!data) return <div className="text-sm text-muted-foreground">ခဏစောင့်ပါ...</div>

  const cards = [
    ['စုစုပေါင်း ရောင်းအား', money(data.sales_total)],
    ['ပစ္စည်းကုန်ကျစရိတ်', money(data.cogs)],
    ['စုစုပေါင်း အမြတ်', money(data.gross_profit)],
    ['ဘောက်ချာအရေအတွက်', data.sale_count.toLocaleString()],
    ['ပျမ်းမျှ ဘောက်ချာတန်ဖိုး', money(data.average_sale)],
    ['အကြွေး ထုတ်ပေးငွေ', money(data.credit_extended)],
    ['အကြွေး ပြန်ဆပ်ငွေ', money(data.collections_total)],
    ['စုစုပေါင်း အကြွေးကျန်', money(data.receivables_total)],
    ['လက်ကျန် ကုန်ပစ္စည်း တန်ဖိုး', money(data.inventory_value ?? '0')],
  ]

  const toDate = new Date(`${data.to}T00:00:00Z`)
  const fromDate = new Date(toDate)
  fromDate.setUTCDate(toDate.getUTCDate() - (dailyPeriod === 'week' ? 6 : 29))
  const salesByDate = new Map(data.daily_sales.map((d) => [d.date, Number(d.total)]))
  const dailyChart: { date: string; sales: number }[] = []
  for (let day = new Date(fromDate); day <= toDate; day.setUTCDate(day.getUTCDate() + 1)) {
    const iso = day.toISOString().slice(0, 10)
    dailyChart.push({ date: iso.slice(5), sales: salesByDate.get(iso) ?? 0 })
  }
  const topProductsChart = data.top_products.slice(0, 6).map((r) => ({
    name: r.product?.name ?? 'ပစ္စည်း',
    qty: Number(r.qty),
  }))

  return (
    <div className="space-y-6">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'အစီရင်ခံစာများ' }]} />
      <PageHeader title="အစီရင်ခံစာများ" description={`${data.from} မှ ${data.to} အထိ လုပ်ငန်းအကျဉ်း`} />
      <Card>
        <CardContent className="flex flex-wrap items-end gap-4 pt-6">
          <div className="space-y-2"><Label>စတင်ရက်စွဲ</Label><Input type="date" className="w-44" value={from || data.from} onChange={(e) => setRange('from', e.target.value)} /></div>
          <div className="space-y-2"><Label>ဆုံးရက်စွဲ</Label><Input type="date" className="w-44" value={to || data.to} onChange={(e) => setRange('to', e.target.value)} /></div>
          {(from || to) && <Button variant="outline" onClick={() => setParams(new URLSearchParams())}>ရက်စွဲ ပြန်သတ်မှတ်မည်</Button>}
        </CardContent>
      </Card>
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
          {dailyChart.length === 0 ? (
            <div className="text-sm text-muted-foreground">ရောင်းအား မရှိသေးပါ</div>
          ) : (
            <ChartContainer config={dailyConfig} className="h-96 w-full">
              <AreaChart data={dailyChart} margin={{ top: 12, right: 16, left: 8, bottom: 0 }}>
                <CartesianGrid vertical={false} />
                <XAxis dataKey="date" tickLine={false} axisLine={false} tickMargin={8} minTickGap={16} />
                <YAxis tickLine={false} axisLine={false} tickMargin={8} width={72} tickFormatter={(v) => Number(v).toLocaleString()} />
                <ChartTooltip content={<ChartTooltipContent formatter={(value) => money(Number(value ?? 0))} />} />
                <Area type="monotone" dataKey="sales" stroke="var(--color-sales)" fill="var(--color-sales)" fillOpacity={0.2} strokeWidth={2} />
              </AreaChart>
            </ChartContainer>
          )}
        </CardContent>
      </Card>
      <Card>
        <CardHeader>
          <CardTitle>အရောင်းရဆုံး ပစ္စည်းများ</CardTitle>
          <CardDescription>အရောင်းအရေအတွက် အများဆုံး ပစ္စည်း ၆ မျိုး</CardDescription>
        </CardHeader>
        <CardContent>
          {topProductsChart.length === 0 ? (
            <div className="text-sm text-muted-foreground">ရောင်းအား မရှိသေးပါ</div>
          ) : (
            <ChartContainer config={productsConfig} className="h-72 w-full">
              <BarChart data={topProductsChart} layout="vertical" margin={{ top: 0, right: 12, left: 8, bottom: 0 }}>
                <CartesianGrid horizontal={false} />
                <XAxis type="number" tickLine={false} axisLine={false} tickMargin={8} />
                <YAxis type="category" dataKey="name" tickLine={false} axisLine={false} tickMargin={8} width={120} />
                <ChartTooltip content={<ChartTooltipContent formatter={(value) => `${Number(value ?? 0).toLocaleString()} ခု`} />} />
                <Bar dataKey="qty" fill="var(--color-qty)" radius={4} />
              </BarChart>
            </ChartContainer>
          )}
        </CardContent>
      </Card>
      <div className="grid gap-4 xl:grid-cols-2">
        <Card>
          <CardHeader><CardTitle>အကြွေးအများဆုံး ဖောက်သည်များ</CardTitle></CardHeader>
          <CardContent className="space-y-2">
            {data.top_debtors.length === 0 && <div className="text-sm text-muted-foreground">အကြွေးကျန် ဖောက်သည် မရှိပါ</div>}
            {data.top_debtors.map((c) => (
              <div key={c.id} className="flex justify-between border-b py-1 text-sm last:border-0">
                <Link to={`/customers/${c.id}/statement`} className="text-primary hover:underline">{c.name}</Link>
                <span className="font-medium text-destructive">{money(c.outstanding_balance)}</span>
              </div>
            ))}
          </CardContent>
        </Card>
        <Card>
          <CardHeader><CardTitle>လက်ကျန်နည်း ပစ္စည်းများ</CardTitle></CardHeader>
          <CardContent className="space-y-2">
            {data.low_stock.length === 0 && <div className="text-sm text-muted-foreground">လက်ကျန်နည်း ပစ္စည်း မရှိပါ</div>}
            {data.low_stock.map((p) => (
              <div key={p.id} className="flex justify-between border-b py-1 text-sm last:border-0">
                <span>{p.name}</span>
                <span className="text-destructive">{Number(p.stock).toLocaleString()} / {Number(p.min_stock).toLocaleString()} {p.unit?.name ?? ''}</span>
              </div>
            ))}
            <Button variant="outline" size="sm" asChild><Link to="/inventory">လက်ကျန်စာရင်း ကြည့်မည်</Link></Button>
          </CardContent>
        </Card>
      </div>
    </div>
  )
}
