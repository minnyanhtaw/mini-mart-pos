import { useState } from 'react'
import { Link } from 'react-router-dom'
import { toast } from 'sonner'
import { Plus, Pencil, Trash2 } from 'lucide-react'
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
import { useCategories, type Category } from '../hooks/useCategories'
import { useTableRowKeyboard } from '@/hooks/useTableRowKeyboard'

export function CategoriesListPage() {
  const { items, loading, search, setSearch, status, setStatus, sort, dir, toggleSort, setPage, meta, load } = useCategories()
  const onRowKeyDown = useTableRowKeyboard()
  const [target, setTarget] = useState<Category | null>(null)

  const onDelete = async () => {
    if (!target) return
    try { await api.delete(`/categories/${target.id}`); toast.success('အမျိုးအစား ဖျက်ပြီးပါပြီ'); setTarget(null); void load() }
    catch (err: any) { toast.error(err.response?.data?.message || 'ဖျက်၍မရပါ') }
  }

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'အမျိုးအစားများ' }]} />
      <PageHeader title="အမျိုးအစားများ" description="ကုန်ပစ္စည်း အမျိုးအစားများကို စီမံပါ" action={<Button asChild><Link to="/categories/create"><Plus className="mr-1 size-4" />အသစ်ထည့်မည်</Link></Button>} />
      <Card>
        <CardContent className="space-y-4 pt-6">
          <ListToolbar search={search} onSearchChange={setSearch} placeholder="အမျိုးအစား ရှာဖွေရန်...">
            <SearchableSelect className="w-40" value={status} onChange={setStatus} placeholder="အခြေအနေအားလုံး" options={[{ value: '', label: 'အခြေအနေအားလုံး' }, { value: '1', label: 'အသုံးပြု' }, { value: '0', label: 'ပိတ်ထား' }]} />
          </ListToolbar>
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead><tr className="border-b text-left text-muted-foreground">
                <SortableHead label="အမည်" column="name" sort={sort} dir={dir} onSort={toggleSort} />
                <SortableHead label="ပစ္စည်းအရေအတွက်" column="products_count" sort={sort} dir={dir} onSort={toggleSort} />
                <th className="py-2 pr-3">အခြေအနေ</th>
                <th className="py-2 text-right">လုပ်ဆောင်ချက်</th>
              </tr></thead>
              <tbody onKeyDown={onRowKeyDown}>
                {loading && <tr><td className="py-8 text-center text-muted-foreground" colSpan={4}>ခဏစောင့်ပါ...</td></tr>}
                {!loading && items.map((c) => (
                  <tr key={c.id} tabIndex={0} data-row-index data-row-href={`/categories/${c.id}/edit`} className="border-b last:border-0 outline-none transition-colors hover:bg-muted/50 focus-visible:ring-2 focus-visible:ring-ring">
                    <td className="py-2 pr-3 font-medium">{c.name}</td>
                    <td className="py-2 pr-3">{c.products_count ?? 0}</td>
                    <td className="py-2 pr-3">{c.is_active ? 'အသုံးပြု' : 'ပိတ်ထား'}</td>
                    <td className="py-2"><div className="flex justify-end gap-2">
                      <Button size="sm" variant="outline" asChild><Link to={`/categories/${c.id}/edit`}><Pencil className="mr-1 size-3.5" />ပြင်မည်</Link></Button>
                      <Button size="sm" variant="destructive" onClick={() => setTarget(c)}><Trash2 className="mr-1 size-3.5" />ဖျက်မည်</Button>
                    </div></td>
                  </tr>
                ))}
                {!loading && items.length === 0 && (
                  <tr><td className="py-12 text-center" colSpan={4}>
                    <div className="space-y-2">
                      <p className="text-muted-foreground">အမျိုးအစား မတွေ့ရှိပါ</p>
                      <Button asChild size="sm"><Link to="/categories/create"><Plus className="mr-1 size-4" />အမျိုးအစား အသစ်ထည့်မည်</Link></Button>
                    </div>
                  </td></tr>
                )}
              </tbody>
            </table>
          </div>
          <PaginationBar page={meta.current_page} lastPage={meta.last_page} total={meta.total} onPageChange={setPage} />
        </CardContent>
      </Card>
      <ConfirmDialog open={!!target} title="အမျိုးအစား ဖျက်မည်" description={`"${target?.name ?? ''}" ကို ဖျက်မှာ သေချာပါသလား။`} destructive onOpenChange={(o) => !o && setTarget(null)} onConfirm={() => void onDelete()} />
    </div>
  )
}
