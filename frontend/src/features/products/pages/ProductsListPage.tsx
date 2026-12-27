import { useState } from 'react'
import { Link } from 'react-router-dom'
import { toast } from 'sonner'
import { Plus, Pencil, Trash2 } from 'lucide-react'
import { api, productImageUrl } from '@/lib/api'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { ListToolbar } from '@/components/common/ListToolbar'
import { PaginationBar } from '@/components/common/PaginationBar'
import { ConfirmDialog } from '@/components/common/ConfirmDialog'
import { SortableHead } from '@/components/common/SortableHead'
import { SearchableSelect } from '@/components/ui/searchable-select'
import { useProducts, stockBreakdown, type Product } from '../hooks/useProducts'
import { useTableRowKeyboard } from '@/hooks/useTableRowKeyboard'

const money = (n: string | number) => Number(n).toLocaleString() + ' ကျပ်'

export function ProductsListPage() {
  const { items, loading, search, setSearch, status, setStatus, categoryId, setCategoryId, sort, dir, toggleSort, setPage, meta, categories, load } = useProducts()
  const onRowKeyDown = useTableRowKeyboard()
  const [target, setTarget] = useState<Product | null>(null)

  const onDelete = async () => {
    if (!target) return
    try { await api.delete(`/products/${target.id}`); toast.success('ပစ္စည်း ဖျက်ပြီးပါပြီ'); setTarget(null); void load() }
    catch (err: any) { toast.error(err.response?.data?.message || 'ဖျက်၍မရပါ') }
  }

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ပစ္စည်းများ' }]} />
      <PageHeader title="ပစ္စည်းများ" description="ကုန်ပစ္စည်းများ၊ စျေးနှုန်းနှင့် လက်ကျန်ကို စီမံပါ" action={<Button asChild><Link to="/products/create"><Plus className="mr-1 size-4" />အသစ်ထည့်မည်</Link></Button>} />
      <Card>
        <CardContent className="space-y-4 pt-6">
          <ListToolbar search={search} onSearchChange={setSearch} placeholder="အမည်/ဘားကုဒ်/ကုန်ပစ္စည်းကုဒ် ရှာဖွေရန်...">
            <SearchableSelect className="w-48" value={categoryId} onChange={setCategoryId} placeholder="အမျိုးအစားအားလုံး" options={[{ value: '', label: 'အမျိုးအစားအားလုံး' }, ...categories.map((c) => ({ value: String(c.id), label: c.name }))]} />
            <SearchableSelect className="w-40" value={status} onChange={setStatus} placeholder="အခြေအနေအားလုံး" options={[{ value: '', label: 'အခြေအနေအားလုံး' }, { value: 'active', label: 'အသုံးပြု' }, { value: 'inactive', label: 'ပိတ်ထား' }]} />
          </ListToolbar>
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead><tr className="border-b text-left text-muted-foreground">
                <SortableHead label="အမည်" column="name" sort={sort} dir={dir} onSort={toggleSort} />
                <th className="py-2 pr-3">ဘားကုဒ်</th>
                <th className="py-2 pr-3">အမျိုးအစား</th>
                <th className="py-2 pr-3">ယူနစ်</th>
                <SortableHead label="ရောင်းဈေး" column="selling_price" sort={sort} dir={dir} onSort={toggleSort} />
                <SortableHead label="လက်ကျန်" column="stock" sort={sort} dir={dir} onSort={toggleSort} />
                <th className="py-2 text-right">လုပ်ဆောင်ချက်</th>
              </tr></thead>
              <tbody onKeyDown={onRowKeyDown}>
                {loading && <tr><td className="py-8 text-center text-muted-foreground" colSpan={7}>ခဏစောင့်ပါ...</td></tr>}
                {!loading && items.map((p) => (
                  <tr key={p.id} tabIndex={0} data-row-index data-row-href={`/products/${p.id}/edit`} className="border-b last:border-0 outline-none transition-colors hover:bg-muted/50 focus-visible:ring-2 focus-visible:ring-ring">
                    <td className="py-2 pr-3 font-medium">
                      <div className="flex items-center gap-3">
                        {p.image_path || p.image_url ? <img src={productImageUrl(p)} alt={p.name} className="size-10 shrink-0 rounded-md border object-cover" /> : null}
                        <div>{p.name}<div className="text-xs text-muted-foreground">{p.sku || '-'}</div></div>
                      </div>
                    </td>
                    <td className="py-2 pr-3">{p.barcode || '-'}</td>
                    <td className="py-2 pr-3">{p.category?.name || '-'}</td>
                    <td className="py-2 pr-3">{p.unit?.name || '-'}</td>
                    <td className="py-2 pr-3">{money(p.selling_price)}</td>
                    <td className="py-2 pr-3">{stockBreakdown(p)}</td>
                    <td className="py-2"><div className="flex justify-end gap-2">
                      <Button size="sm" variant="outline" asChild><Link to={`/products/${p.id}/edit`}><Pencil className="mr-1 size-3.5" />ပြင်မည်</Link></Button>
                      <Button size="sm" variant="destructive" onClick={() => setTarget(p)}><Trash2 className="mr-1 size-3.5" />ဖျက်မည်</Button>
                    </div></td>
                  </tr>
                ))}
                {!loading && items.length === 0 && (
                  <tr><td className="py-12 text-center" colSpan={7}>
                    <div className="space-y-2">
                      <p className="text-muted-foreground">ပစ္စည်း မတွေ့ရှိပါ</p>
                      <Button asChild size="sm"><Link to="/products/create"><Plus className="mr-1 size-4" />ပစ္စည်း အသစ်ထည့်မည်</Link></Button>
                    </div>
                  </td></tr>
                )}
              </tbody>
            </table>
          </div>
          <PaginationBar page={meta.current_page} lastPage={meta.last_page} total={meta.total} onPageChange={setPage} />
        </CardContent>
      </Card>
      <ConfirmDialog open={!!target} title="ပစ္စည်း ဖျက်မည်" description={`"${target?.name ?? ''}" ကို ဖျက်မှာ သေချာပါသလား။`} destructive onOpenChange={(o) => !o && setTarget(null)} onConfirm={() => void onDelete()} />
    </div>
  )
}
