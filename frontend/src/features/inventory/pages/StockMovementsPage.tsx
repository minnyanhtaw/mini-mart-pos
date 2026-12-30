import { Card, CardContent } from '@/components/ui/card'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { PaginationBar } from '@/components/common/PaginationBar'
import { SearchableSelect } from '@/components/ui/searchable-select'
import { movementTypeLabel, useStockMovements, type StockMovement } from '../hooks/useStockMovements'
import { movementCostText, movementQuantityText } from '../lib/movement-display'

function MovementQuantity({ m }: { m: StockMovement }) {
  const text = movementQuantityText(m)
  return (
    <td className={`py-2 pr-3 font-medium ${text.negative ? 'text-destructive' : 'text-primary'}`}>
      <div>{text.primary}</div>
      {text.secondary && <div className="text-xs font-normal text-muted-foreground">{text.secondary}</div>}
    </td>
  )
}

function MovementCost({ m }: { m: StockMovement }) {
  const text = movementCostText(m)
  return (
    <td className="py-2 pr-3">
      <div>{text.primary}</div>
      {text.secondary && <div className="text-xs text-muted-foreground">{text.secondary}</div>}
    </td>
  )
}

export function StockMovementsPage() {
  const { items, loading, type, setType, setPage, meta } = useStockMovements()

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'လက်ကျန်စာရင်း', to: '/inventory' }, { label: 'လှုပ်ရှားမှု မှတ်တမ်း' }]} />
      <PageHeader title="လှုပ်ရှားမှု မှတ်တမ်း" description="ပစ္စည်း ဝင်/ထွက် မှတ်တမ်းများ" />
      <Card>
        <CardContent className="space-y-4 pt-6">
          <div className="flex flex-wrap items-center gap-2">
            <SearchableSelect className="w-48" value={type} onChange={setType} placeholder="လှုပ်ရှားမှုအားလုံး" options={[{ value: '', label: 'လှုပ်ရှားမှုအားလုံး' }, { value: 'in', label: 'ဝင်ရောက်' }, { value: 'out', label: 'ထွက်ရှိ' }, { value: 'sale', label: 'ရောင်းချ' }, { value: 'return', label: 'ပြန်ရ' }, { value: 'opening', label: 'စတင်လက်ကျန်' }]} />
          </div>
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead><tr className="border-b text-left text-muted-foreground">
                <th className="py-2 pr-3">အချိန်</th>
                <th className="py-2 pr-3">ပစ္စည်း</th>
                <th className="py-2 pr-3">လှုပ်ရှားမှု</th>
                <th className="py-2 pr-3">အရေအတွက်</th>
                <th className="py-2 pr-3">ဝယ်ဈေး / ကုန်ကျစရိတ်</th>
                <th className="py-2 pr-3">မှတ်ချက်</th>
                <th className="py-2 pr-3">ပြုလုပ်သူ</th>
              </tr></thead>
              <tbody>
                {loading && <tr><td className="py-8 text-center text-muted-foreground" colSpan={7}>ခဏစောင့်ပါ...</td></tr>}
                {!loading && items.map((m) => (
                  <tr key={m.id} className="border-b last:border-0 transition-colors hover:bg-muted/50">
                    <td className="py-2 pr-3">{new Date(m.created_at).toLocaleString()}</td>
                    <td className="py-2 pr-3 font-medium">{m.product?.name ?? '-'}</td>
                    <td className="py-2 pr-3">{movementTypeLabel(m.type)}</td>
                    <MovementQuantity m={m} />
                    <MovementCost m={m} />
                    <td className="py-2 pr-3">{m.note || '-'}</td>
                    <td className="py-2 pr-3">{m.user?.name || '-'}</td>
                  </tr>
                ))}
                {!loading && items.length === 0 && <tr><td className="py-12 text-center text-muted-foreground" colSpan={7}>မှတ်တမ်း မရှိသေးပါ</td></tr>}
              </tbody>
            </table>
          </div>
          <PaginationBar page={meta.current_page} lastPage={meta.last_page} total={meta.total} onPageChange={setPage} />
        </CardContent>
      </Card>
    </div>
  )
}
