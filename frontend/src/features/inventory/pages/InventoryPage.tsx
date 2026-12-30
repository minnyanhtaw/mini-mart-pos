import { useState } from 'react'
import { Link } from 'react-router-dom'
import { toast } from 'sonner'
import { History, Plus, SlidersHorizontal } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { NumberInput } from '@/components/ui/number-input'
import { Label } from '@/components/ui/label'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { api } from '@/lib/api'
import { Card, CardContent } from '@/components/ui/card'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { ListToolbar } from '@/components/common/ListToolbar'
import { PaginationBar } from '@/components/common/PaginationBar'
import { SortableHead } from '@/components/common/SortableHead'
import { SearchableSelect } from '@/components/ui/searchable-select'
import { conversionForUnit, cumulativeConversions, stockBreakdown, type Product } from '@/features/products/hooks/useProducts'
import { useInventory } from '../hooks/useInventory'
import { StockAdjustForm } from '../components/StockAdjustForm'
import { formatMmk, multiplyCostByInt } from '@/lib/money'

const money = (n: string | number | null | undefined) => formatMmk(n) + ' ကျပ်'

type PriceForm = {
  selling_price: string
  wholesale_price: string
  product_units: Record<number, { selling_price: string; wholesale_price: string }>
}

function toPriceForm(product: Product): PriceForm {
  return {
    selling_price: String(product.selling_price ?? '0'),
    wholesale_price: String(product.wholesale_price ?? '0'),
    product_units: Object.fromEntries((product.product_units ?? []).map((u) => [u.unit_id, {
      selling_price: String(u.selling_price ?? ''),
      wholesale_price: String(u.wholesale_price ?? ''),
    }])),
  }
}

const validPrice = (value: string, required = false) =>
  (value.trim() === '' && !required) || (value.trim() !== '' && Number.isInteger(Number(value)) && Number(value) >= 0)

const toIntOrNull = (value: string) => value.trim() === '' ? null : Number(value)

const unitPurchaseCosts = (p: Product) => cumulativeConversions(p)
  .filter((u) => u.factor > 1)
  .map((u) => {
    const row = p.product_units?.find((x) => x.unit_id === u.unit_id)
    const cost = row?.purchase_price != null ? String(row.purchase_price) : multiplyCostByInt(String(p.purchase_price ?? '0'), u.factor)
    return `၁ ${row?.unit?.name ?? ''} = ${money(cost)}`
  })
  .join(' · ')

export function InventoryPage() {
  const { items, categories, loading, search, setSearch, stockStatus, setStockStatus, categoryId, setCategoryId, sort, dir, toggleSort, setPage, meta, load } = useInventory()
  const [selectedProductId, setSelectedProductId] = useState<number | undefined>(undefined)
  const [dialogOpen, setDialogOpen] = useState(false)
  const [pricePrompt, setPricePrompt] = useState<Product | null>(null)
  const [priceInitial, setPriceInitial] = useState<PriceForm | null>(null)
  const [priceForm, setPriceForm] = useState<PriceForm | null>(null)
  const [savingPrice, setSavingPrice] = useState(false)

  const priceChanged = !!pricePrompt && !!priceInitial && !!priceForm && JSON.stringify(priceForm) !== JSON.stringify(priceInitial)
  const priceValid = !!pricePrompt && !!priceForm &&
    validPrice(priceForm.selling_price, true) && validPrice(priceForm.wholesale_price) &&
    (pricePrompt.product_units ?? []).every((u) => {
      const row = priceForm.product_units[u.unit_id]
      return !!row && validPrice(row.selling_price) && validPrice(row.wholesale_price)
    })

  const openPricePrompt = (product: Product) => {
    const initial = toPriceForm(product)
    setPricePrompt(product)
    setPriceInitial(initial)
    setPriceForm(initial)
  }

  const setUnitPrice = (unitId: number, key: 'selling_price' | 'wholesale_price', value: string) => {
    setPriceForm((prev) => prev ? {
      ...prev,
      product_units: {
        ...prev.product_units,
        [unitId]: { ...(prev.product_units[unitId] ?? { selling_price: '', wholesale_price: '' }), [key]: value },
      },
    } : prev)
  }

  const openAdjust = (id?: number) => {
    setSelectedProductId(id)
    setDialogOpen(true)
  }

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'လက်ကျန်စာရင်း' }]} />
      <PageHeader title="လက်ကျန်စာရင်း" description="ပစ္စည်းလက်ကျန်နှင့် ဝင်/ထွက် ပြင်ဆင်ပါ" action={
        <div className="flex gap-2">
          <Button onClick={() => openAdjust()}><Plus className="mr-1 size-4" />လက်ကျန် ပြင်ဆင်ရန်</Button>
          <Button variant="outline" asChild><Link to="/stock-movements"><History className="mr-1 size-4" />လှုပ်ရှားမှု မှတ်တမ်း</Link></Button>
        </div>
      } />
      <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
        <DialogContent className="max-w-4xl">
          <DialogHeader>
            <DialogTitle>လက်ကျန် ပြင်ဆင်ရန်</DialogTitle>
            <DialogDescription>ပစ္စည်းနှင့် ယူနစ်ရွေး၍ ဝင်/ထွက် မှတ်တမ်းတင်ပါ</DialogDescription>
          </DialogHeader>
          <StockAdjustForm key={dialogOpen ? String(selectedProductId ?? 'new') : 'closed'} initialProductId={selectedProductId}
            onRestocked={(product, type) => {
              setDialogOpen(false)
              void load()
              if (type !== 'out') openPricePrompt(product)
            }}
            onCancel={() => setDialogOpen(false)} />
        </DialogContent>
      </Dialog>
      <Dialog open={!!pricePrompt} onOpenChange={(open) => { if (!open) setPricePrompt(null) }}>
        <DialogContent className="max-w-4xl">
          <DialogHeader>
            <DialogTitle>ရောင်းဈေးများ ပြောင်းလိုပါသလား?</DialogTitle>
            <DialogDescription>{pricePrompt?.name} · လက်ကျန် {pricePrompt ? stockBreakdown(pricePrompt) : ''}</DialogDescription>
          </DialogHeader>
          <form className="space-y-4" onSubmit={(e) => {
            e.preventDefault()
            if (!pricePrompt || !priceForm || !priceValid) return
            if (!priceChanged) {
              setPricePrompt(null)
              return
            }
            setSavingPrice(true)
            api.patch(`/products/${pricePrompt.id}/prices`, {
              selling_price: Number(priceForm.selling_price),
              wholesale_price: toIntOrNull(priceForm.wholesale_price),
              product_units: (pricePrompt.product_units ?? []).map((u) => ({
                id: u.id,
                selling_price: toIntOrNull(priceForm.product_units[u.unit_id].selling_price),
                wholesale_price: toIntOrNull(priceForm.product_units[u.unit_id].wholesale_price),
              })),
            }).then(() => {
              toast.success('ရောင်းဈေးများ ပြောင်းလဲပြီးပါပြီ')
              setPricePrompt(null)
              void load()
            }).catch((err: any) => {
              toast.error(err.response?.data?.message || 'ရောင်းဈေး ပြောင်း၍မရပါ')
            }).finally(() => setSavingPrice(false))
          }} noValidate>
            {pricePrompt && (
              <div className="space-y-1 rounded-md bg-muted/50 px-3 py-2 text-sm">
                <p>လက်ရှိ ဝယ်ဈေး: <strong>{money(pricePrompt.purchase_price)}</strong>{pricePrompt.unit?.name ? ` / ၁ ${pricePrompt.unit.name}` : ''}</p>
                {unitPurchaseCosts(pricePrompt) && <p className="text-xs text-muted-foreground">{unitPurchaseCosts(pricePrompt)}</p>}
              </div>
            )}
            <div className="space-y-2">
              <div className="grid gap-2 rounded-md border p-3 sm:grid-cols-[1fr_1fr_1fr] sm:items-end">
                <div className="text-sm font-medium">ယူနစ်</div>
                <div className="text-sm font-medium">လက်လီဈေး</div>
                <div className="text-sm font-medium">လက်ကားဈေး</div>
                <div className="text-sm">{pricePrompt?.unit?.name ?? 'အခြေခံယူနစ်'}</div>
                <div className="space-y-1">
                  <Label>လက်လီဈေး (ယခင် {money(pricePrompt?.selling_price ?? 0)})</Label>
                  <NumberInput autoFocus min="0" value={priceForm?.selling_price ?? ''} onValueChange={(v) => setPriceForm((f) => f ? { ...f, selling_price: v } : f)} />
                </div>
                <div className="space-y-1">
                  <Label>လက်ကားဈေး (ယခင် {money(pricePrompt?.wholesale_price ?? 0)})</Label>
                  <NumberInput min="0" value={priceForm?.wholesale_price ?? ''} onValueChange={(v) => setPriceForm((f) => f ? { ...f, wholesale_price: v } : f)} />
                </div>
              </div>
              {(pricePrompt?.product_units ?? []).map((u) => {
                const name = u.unit?.name ?? String(u.unit_id)
                const row = priceForm?.product_units[u.unit_id]
                return (
                  <div key={u.id ?? u.unit_id} className="grid gap-2 rounded-md border p-3 sm:grid-cols-[1fr_1fr_1fr] sm:items-end">
                    <div>
                      <div className="text-sm font-medium">{name}</div>
                      <div className="text-xs text-muted-foreground">၁ {name} = {pricePrompt ? conversionForUnit(pricePrompt, u.unit_id) : 1} {pricePrompt?.unit?.name ?? ''} ({u.conversion_factor} × ယခင်ယူနစ်)</div>
                    </div>
                    <div className="space-y-1">
                      <Label>လက်လီဈေး (ယခင် {money(u.selling_price ?? pricePrompt?.selling_price ?? 0)})</Label>
                      <NumberInput min="0" value={row?.selling_price ?? ''} onValueChange={(v) => setUnitPrice(u.unit_id, 'selling_price', v)} />
                    </div>
                    <div className="space-y-1">
                      <Label>လက်ကားဈေး (ယခင် {money(u.wholesale_price ?? pricePrompt?.wholesale_price ?? 0)})</Label>
                      <NumberInput min="0" value={row?.wholesale_price ?? ''} onValueChange={(v) => setUnitPrice(u.unit_id, 'wholesale_price', v)} />
                    </div>
                  </div>
                )
              })}
            </div>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => setPricePrompt(null)}>မပြောင်းပါ</Button>
              <Button type="submit" disabled={savingPrice || !priceValid}>{savingPrice ? 'သိမ်းနေသည်...' : priceChanged ? 'ရောင်းဈေးများ ပြောင်းမည်' : 'ပြီးဆုံးမည်'}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
      <Card>
        <CardContent className="space-y-4 pt-6">
          <ListToolbar search={search} onSearchChange={setSearch} placeholder="အမည်/ဘားကုဒ်/ကုန်ပစ္စည်းကုဒ် ရှာဖွေရန်...">
            <SearchableSelect className="w-48" value={categoryId} onChange={setCategoryId} placeholder="အမျိုးအစားအားလုံး" options={[{ value: '', label: 'အမျိုးအစားအားလုံး' }, ...categories.map((c) => ({ value: String(c.id), label: c.name }))]} />
            <SearchableSelect className="w-40" value={stockStatus} onChange={setStockStatus} placeholder="လက်ကျန်အားလုံး" options={[{ value: '', label: 'လက်ကျန်အားလုံး' }, { value: 'in', label: 'လုံလောက်' }, { value: 'low', label: 'လက်ကျန်နည်း' }, { value: 'out', label: 'လက်ကျန်ကုန်' }]} />
          </ListToolbar>
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead><tr className="border-b text-left text-muted-foreground">
                <SortableHead label="ပစ္စည်း" column="name" sort={sort} dir={dir} onSort={toggleSort} />
                <th className="py-2 pr-3">ယူနစ်</th>
                <SortableHead label="လက်ကျန်" column="stock" sort={sort} dir={dir} onSort={toggleSort} />
                <th className="py-2 pr-3">အနည်းဆုံးလက်ကျန်</th>
                <th className="py-2 pr-3">ဝယ်ဈေး</th>
                <th className="py-2 text-right">လုပ်ဆောင်ချက်</th>
              </tr></thead>
              <tbody>
                {loading && <tr><td className="py-8 text-center text-muted-foreground" colSpan={6}>ခဏစောင့်ပါ...</td></tr>}
                {!loading && items.map((p) => (
                  <tr key={p.id} className="border-b last:border-0 transition-colors hover:bg-muted/50">
                    <td className="py-2 pr-3 font-medium">{p.name}<div className="text-xs text-muted-foreground">{p.sku || '-'}</div></td>
                    <td className="py-2 pr-3">{p.unit?.name || '-'}</td>
                    <td className="py-2 pr-3">
                      <span className={Number(p.stock) <= Number(p.min_stock) ? 'font-semibold text-destructive' : 'font-medium'}>
                        {stockBreakdown(p)}
                      </span>
                    </td>
                    <td className="py-2 pr-3">{Number(p.min_stock).toLocaleString()} {p.unit?.name ?? ''}</td>
                    <td className="py-2 pr-3">
                      <div>{money(p.purchase_price)}{p.unit?.name ? ` / ၁ ${p.unit.name}` : ''}</div>
                      {unitPurchaseCosts(p) && <div className="text-xs text-muted-foreground">{unitPurchaseCosts(p)}</div>}
                    </td>
                    <td className="py-2 text-right">
                      <Button size="sm" variant="outline" onClick={() => openAdjust(p.id)}><SlidersHorizontal className="mr-1 size-3.5" />ပြင်မည်</Button>
                    </td>
                  </tr>
                ))}
                {!loading && items.length === 0 && <tr><td className="py-12 text-center text-muted-foreground" colSpan={6}>ပစ္စည်း မတွေ့ရှိပါ</td></tr>}
              </tbody>
            </table>
          </div>
          <PaginationBar page={meta.current_page} lastPage={meta.last_page} total={meta.total} onPageChange={setPage} />
        </CardContent>
      </Card>
    </div>
  )
}
