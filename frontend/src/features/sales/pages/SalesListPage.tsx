import { useState } from 'react'
import { Link } from 'react-router-dom'
import { toast } from 'sonner'
import { Eye, Plus, Trash2 } from 'lucide-react'
import { api } from '@/lib/api'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { ListToolbar } from '@/components/common/ListToolbar'
import { PaginationBar } from '@/components/common/PaginationBar'
import { ConfirmDialog } from '@/components/common/ConfirmDialog'
import { SortableHead } from '@/components/common/SortableHead'
import { SearchableSelect } from '@/components/ui/searchable-select'
import { useSales, paymentStatusLabel, type Sale } from '../hooks/useSales'

const money = (n: string | number) => Number(n).toLocaleString() + ' ကျပ်'

export function SalesListPage() {
  const { items, loading, search, setSearch, paymentStatus, setPaymentStatus, saleType, setSaleType, sort, dir, toggleSort, setPage, meta, load } = useSales()
  const [target, setTarget] = useState<Sale | null>(null)

  const onDelete = async () => {
    if (!target) return
    try { await api.delete(`/sales/${target.id}`); toast.success('ရောင်းအား ပြန်ဖျက်ပြီးပါပြီ'); setTarget(null); void load() }
    catch (err: any) { toast.error(err.response?.data?.message || 'ဖျက်၍မရပါ') }
  }

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ရောင်းအားများ' }]} />
      <PageHeader title="ရောင်းအားများ" description="ဘောက်ချာနှင့် ငွေပေးချေမှု မှတ်တမ်းများ" action={<Button asChild><Link to="/pos"><Plus className="mr-1 size-4" />ရောင်းချမည်</Link></Button>} />
      <Card>
        <CardContent className="space-y-4 pt-6">
          <ListToolbar search={search} onSearchChange={setSearch} placeholder="ဘောက်ချာ/ဖောက်သည် ရှာဖွေရန်...">
            <SearchableSelect className="w-48" value={paymentStatus} onChange={setPaymentStatus} placeholder="ငွေပေးချေမှုအားလုံး" options={[{ value: '', label: 'ငွေပေးချေမှုအားလုံး' }, { value: 'paid', label: 'ပေးဆပ်ပြီး' }, { value: 'due', label: 'ကျန်ငွေရှိ' }]} />
            <SearchableSelect className="w-40" value={saleType} onChange={setSaleType} placeholder="ရောင်းအမျိုးအစားအားလုံး" options={[{ value: '', label: 'ရောင်းအမျိုးအစားအားလုံး' }, { value: 'retail', label: 'လက်လီ' }, { value: 'wholesale', label: 'လက်ကား' }]} />
          </ListToolbar>
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead><tr className="border-b text-left text-muted-foreground">
                <SortableHead label="ဘောက်ချာ" column="invoice_no" sort={sort} dir={dir} onSort={toggleSort} />
                <th className="py-2 pr-3">ဖောက်သည်</th>
                <th className="py-2 pr-3">ပစ္စည်းအရေအတွက်</th>
                <SortableHead label="စုစုပေါင်း" column="grand_total" sort={sort} dir={dir} onSort={toggleSort} />
                <th className="py-2 pr-3">ငွေပေးချေမှု</th>
                <SortableHead label="အချိန်" column="created_at" sort={sort} dir={dir} onSort={toggleSort} />
                <th className="py-2 text-right">လုပ်ဆောင်ချက်</th>
              </tr></thead>
              <tbody>
                {loading && <tr><td className="py-8 text-center text-muted-foreground" colSpan={7}>ခဏစောင့်ပါ...</td></tr>}
                {!loading && items.map((s) => (
                  <tr key={s.id} className="border-b last:border-0 transition-colors hover:bg-muted/50">
                    <td className="py-2 pr-3 font-medium"><Link to={`/sales/${s.id}`} className="text-primary hover:underline">{s.invoice_no}</Link></td>
                    <td className="py-2 pr-3">{s.customer?.name ?? 'လျှောက်လာဖောက်သည်'}</td>
                    <td className="py-2 pr-3">{s.items_count ?? '-'}</td>
                    <td className="py-2 pr-3">{money(s.grand_total)}</td>
                    <td className="py-2 pr-3">{paymentStatusLabel(s.payment_status)}</td>
                    <td className="py-2 pr-3">{new Date(s.created_at).toLocaleString()}</td>
                    <td className="py-2"><div className="flex justify-end gap-2">
                      <Button size="sm" variant="outline" asChild><Link to={`/sales/${s.id}`}><Eye className="mr-1 size-3.5" />ကြည့်မည်</Link></Button>
                      <Button size="sm" variant="destructive" onClick={() => setTarget(s)}><Trash2 className="mr-1 size-3.5" />ပြန်ဖျက်မည်</Button>
                    </div></td>
                  </tr>
                ))}
                {!loading && items.length === 0 && (
                  <tr><td className="py-12 text-center" colSpan={7}>
                    <div className="space-y-2">
                      <p className="text-muted-foreground">ရောင်းအား မရှိသေးပါ</p>
                      <Button asChild size="sm"><Link to="/pos"><Plus className="mr-1 size-4" />ရောင်းချမည်</Link></Button>
                    </div>
                  </td></tr>
                )}
              </tbody>
            </table>
          </div>
          <PaginationBar page={meta.current_page} lastPage={meta.last_page} total={meta.total} onPageChange={setPage} />
        </CardContent>
      </Card>
      <ConfirmDialog open={!!target} title="ရောင်းအား ပြန်ဖျက်မည်" description={`"${target?.invoice_no ?? ''}" ကို ပြန်ဖျက်၍ လက်ကျန်ပြန်ထည့်မှာ သေချာပါသလား။`} destructive onOpenChange={(o) => !o && setTarget(null)} onConfirm={() => void onDelete()} />
    </div>
  )
}
