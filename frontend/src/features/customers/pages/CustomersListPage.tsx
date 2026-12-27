import { useState } from 'react'
import { Link } from 'react-router-dom'
import { toast } from 'sonner'
import { Plus, Pencil, Trash2, FileText, Wallet } from 'lucide-react'
import { api } from '@/lib/api'
import { Button } from '@/components/ui/button'
import { RepaymentDialog } from '../components/RepaymentDialog'
import { Card, CardContent } from '@/components/ui/card'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { ListToolbar } from '@/components/common/ListToolbar'
import { PaginationBar } from '@/components/common/PaginationBar'
import { ConfirmDialog } from '@/components/common/ConfirmDialog'
import { SortableHead } from '@/components/common/SortableHead'
import { useCustomers, type Customer } from '../hooks/useCustomers'
import { useTableRowKeyboard } from '@/hooks/useTableRowKeyboard'

const money = (n: string | number) => Number(n).toLocaleString() + ' ကျပ်'

export function CustomersListPage() {
  const { items, loading, search, setSearch, sort, dir, toggleSort, setPage, meta, load, creditStatus, setCreditStatus } = useCustomers()
  const onRowKeyDown = useTableRowKeyboard()
  const [target, setTarget] = useState<Customer | null>(null)
  const [repayTarget, setRepayTarget] = useState<Customer | null>(null)

  const onDelete = async () => {
    if (!target) return
    try { await api.delete(`/customers/${target.id}`); toast.success('ဖောက်သည် ဖျက်ပြီးပါပြီ'); setTarget(null); void load() }
    catch (err: any) { toast.error(err.response?.data?.message || 'ဖျက်၍မရပါ') }
  }

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ဖောက်သည်များ' }]} />
      <PageHeader title="ဖောက်သည်များ" description="ဖောက်သည်အမည်နှင့် အကြွေးကျန်ငွေ စီမံပါ" action={<Button asChild><Link to="/customers/create"><Plus className="mr-1 size-4" />အသစ်ထည့်မည်</Link></Button>} />
      <Card>
        <CardContent className="space-y-4 pt-6">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="min-w-64 flex-1">
              <ListToolbar search={search} onSearchChange={setSearch} placeholder="ဖောက်သည်အမည် ရှာဖွေရန်..." />
            </div>
            <select className="h-9 rounded-md border bg-background px-3 text-sm" value={creditStatus} onChange={(e) => setCreditStatus(e.target.value)}>
              <option value="">အားလုံး</option>
              <option value="due">အကြွေးကျန်သူများ</option>
              <option value="clear">အကြွေးကင်းသူများ</option>
            </select>
          </div>
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead><tr className="border-b text-left text-muted-foreground">
                <SortableHead label="အမည်" column="name" sort={sort} dir={dir} onSort={toggleSort} />
                <SortableHead label="အကြွေးကျန်ငွေ" column="outstanding_balance" sort={sort} dir={dir} onSort={toggleSort} />
                <th className="py-2 text-right">လုပ်ဆောင်ချက်</th>
              </tr></thead>
              <tbody onKeyDown={onRowKeyDown}>
                {loading && <tr><td className="py-8 text-center text-muted-foreground" colSpan={3}>ခဏစောင့်ပါ...</td></tr>}
                {!loading && items.map((c) => (
                  <tr key={c.id} tabIndex={0} data-row-index data-row-href={`/customers/${c.id}/statement`} className="border-b last:border-0 outline-none transition-colors hover:bg-muted/50 focus-visible:ring-2 focus-visible:ring-ring">
                    <td className="py-2 pr-3 font-medium">{c.name}</td>
                    <td className={`py-2 pr-3 ${Number(c.outstanding_balance) > 0 ? 'font-medium text-destructive' : ''}`}>{money(c.outstanding_balance)}</td>
                    <td className="py-2"><div className="flex justify-end gap-2">
                      <Button size="sm" variant="outline" asChild><Link to={`/customers/${c.id}/statement`}><FileText className="mr-1 size-3.5" />မှတ်တမ်း</Link></Button>
                      {Number(c.outstanding_balance) > 0 && <Button size="sm" variant="outline" onClick={() => setRepayTarget(c)}><Wallet className="mr-1 size-3.5" />ဆပ်ရန်</Button>}
                      <Button size="sm" variant="outline" asChild><Link to={`/customers/${c.id}/edit`}><Pencil className="mr-1 size-3.5" />ပြင်မည်</Link></Button>
                      <Button size="sm" variant="destructive" onClick={() => setTarget(c)}><Trash2 className="mr-1 size-3.5" />ဖျက်မည်</Button>
                    </div></td>
                  </tr>
                ))}
                {!loading && items.length === 0 && (
                  <tr><td className="py-12 text-center" colSpan={3}>
                    <div className="space-y-2">
                      <p className="text-muted-foreground">ဖောက်သည် မတွေ့ရှိပါ</p>
                      <Button asChild size="sm"><Link to="/customers/create"><Plus className="mr-1 size-4" />ဖောက်သည် အသစ်ထည့်မည်</Link></Button>
                    </div>
                  </td></tr>
                )}
              </tbody>
            </table>
          </div>
          <PaginationBar page={meta.current_page} lastPage={meta.last_page} total={meta.total} onPageChange={setPage} />
        </CardContent>
      </Card>
      <ConfirmDialog open={!!target} title="ဖောက်သည် ဖျက်မည်" description={`"${target?.name ?? ''}" ကို ဖျက်မှာ သေချာပါသလား။`} destructive onOpenChange={(o) => !o && setTarget(null)} onConfirm={() => void onDelete()} />
      <RepaymentDialog customer={repayTarget} open={!!repayTarget} onOpenChange={(o) => !o && setRepayTarget(null)} onSuccess={() => void load()} />
    </div>
  )
}
