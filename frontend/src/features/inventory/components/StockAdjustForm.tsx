import { useEffect, useState } from 'react'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NumberInput } from '@/components/ui/number-input'
import { Label } from '@/components/ui/label'
import { DialogFooter } from '@/components/ui/dialog'
import { SearchableSelect } from '@/components/ui/searchable-select'
import { api } from '@/lib/api'
import { conversionForUnit, stockBreakdown, type Product } from '@/features/products/hooks/useProducts'
import { divideCostByInt, formatMmk, multiplyCostByInt } from '@/lib/money'

const money = (n: string | number | null | undefined) => `${formatMmk(n)} ကျပ်`

export function StockAdjustForm({ initialProductId, onRestocked, onCancel }: { initialProductId?: number; onRestocked: (product: Product, type: string) => void; onCancel: () => void }) {
  const [products, setProducts] = useState<Product[]>([])
  const [productId, setProductId] = useState(initialProductId ? String(initialProductId) : '')
  const [unitId, setUnitId] = useState('')
  const [type, setType] = useState('in')
  const [quantity, setQuantity] = useState('')
  const [unitCost, setUnitCost] = useState('')
  const [costTouched, setCostTouched] = useState(false)
  const [note, setNote] = useState('')
  const [submitting, setSubmitting] = useState(false)
  const [errors, setErrors] = useState<{ productId?: boolean; quantity?: boolean }>({})

  useEffect(() => { api.get('/products', { params: { all: 1, status: 'active', sort: 'created_at', dir: 'desc' } }).then((r) => setProducts(r.data.data || r.data || [])).catch(() => undefined) }, [])

  const selectedProduct = products.find((p) => String(p.id) === productId)
  const baseUnitId = selectedProduct ? String(selectedProduct.unit_id ?? selectedProduct.unit?.id ?? '') : ''
  const baseUnitName = selectedProduct?.unit?.name ?? ''
  const baseCost = selectedProduct?.purchase_price != null ? String(selectedProduct.purchase_price) : '0'
  const unitOptions = selectedProduct ? [
    { value: baseUnitId, label: baseUnitName || 'အခြေခံယူနစ်', conversion: 1 },
    ...(selectedProduct.product_units ?? []).filter((u) => String(u.unit_id) !== baseUnitId).map((u) => {
      const conversion = conversionForUnit(selectedProduct, u.unit_id)
      return {
        value: String(u.unit_id),
        label: `${u.unit?.name ?? 'ယူနစ်'} (=${conversion} ${baseUnitName})`,
        conversion,
      }
    }),
  ] : []
  const activeUnitId = unitId || baseUnitId
  const activeUnit = unitOptions.find((u) => u.value === activeUnitId)
  const conversion = activeUnit?.conversion ?? 1
  const unitName = activeUnit?.label.split(' (')[0] ?? baseUnitName
  const costForUnit = (value: string) => {
    if (!selectedProduct) return ''
    if (value === baseUnitId) return baseCost
    const u = (selectedProduct.product_units ?? []).find((x) => String(x.unit_id) === value)
    if (!u) return baseCost
    if (u.purchase_price != null) return String(u.purchase_price)
    return multiplyCostByInt(baseCost, conversionForUnit(selectedProduct, u.unit_id))
  }
  const effectiveUnitCost = costTouched ? unitCost : costForUnit(activeUnitId)
  const qty = Number(quantity || 0)
  const totalBaseUnits = qty * conversion
  const totalCost = multiplyCostByInt(effectiveUnitCost || '0', qty)
  const resultingBaseCost = effectiveUnitCost === '' ? '0' : divideCostByInt(effectiveUnitCost, conversion)

  return (
    <form className="space-y-4" onSubmit={(e) => {
      e.preventDefault()
      const next = { productId: !productId, quantity: !String(quantity).trim() || Number(quantity) <= 0 }
      setErrors(next)
      if (Object.values(next).some(Boolean)) return
      setSubmitting(true)
      api.post('/inventory/adjustments', {
        product_id: Number(productId),
        unit_id: Number(activeUnitId) || undefined,
        type,
        quantity: Number(quantity),
        unit_cost: effectiveUnitCost.trim() === '' ? null : effectiveUnitCost.trim(),
        note: note.trim() || null,
      }).then(async (r) => {
        toast.success('လက်ကျန် ပြင်ဆင်ပြီးပါပြီ')
        if (!selectedProduct) {
          onCancel()
          return
        }
        let nextProduct: Product = {
          ...selectedProduct,
          stock: String(r.data?.product?.stock ?? selectedProduct.stock),
          purchase_price: String(r.data?.product?.purchase_price ?? selectedProduct.purchase_price),
        }
        try {
          const fresh = await api.get(`/products/${selectedProduct.id}`)
          nextProduct = fresh.data
        } catch { /* fallback to adjustment response */ }
        onRestocked(nextProduct, type)
      }).catch((err: any) => {
        toast.error(err.response?.data?.errors?.quantity?.[0] || err.response?.data?.errors?.unit_id?.[0] || err.response?.data?.errors?.unit_cost?.[0] || err.response?.data?.message || 'ပြင်ဆင်၍မရပါ')
      }).finally(() => setSubmitting(false))
    }} noValidate>
      <div className="space-y-2">
        <Label required>ပစ္စည်း</Label>
        <SearchableSelect value={productId} onChange={(v) => {
          const nextProduct = products.find((p) => String(p.id) === v)
          const nextBase = nextProduct ? String(nextProduct.unit_id ?? nextProduct.unit?.id ?? '') : ''
          setProductId(v)
          setUnitId(nextBase)
          setCostTouched(false)
          setErrors((p) => ({ ...p, productId: false }))
        }} placeholder="ရွေးချယ်ပါ" invalid={!!errors.productId}
          options={[{ value: '', label: 'ရွေးချယ်ပါ' }, ...products.map((p) => ({ value: String(p.id), label: `${p.name} (လက်ကျန် ${stockBreakdown(p)})` }))]} />
        {errors.productId && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
      </div>
      <div className="grid gap-4 sm:grid-cols-3">
        <div className="space-y-2">
          <Label>ယူနစ်</Label>
          <SearchableSelect value={activeUnitId} onChange={(v) => { setUnitId(v); setCostTouched(false) }} placeholder="ရွေးချယ်ပါ" options={unitOptions.map(({ value, label }) => ({ value, label }))} />
          {conversion > 1 && <p className="text-xs text-muted-foreground">၁ {unitName} = {conversion} {baseUnitName}</p>}
        </div>
        <div className="space-y-2">
          <Label>လှုပ်ရှားမှု</Label>
          <SearchableSelect value={type} onChange={(v) => { setType(v); setCostTouched(false) }} options={[{ value: 'in', label: 'ဝင်ရောက်' }, { value: 'out', label: 'ထွက်ရှိ' }, { value: 'opening', label: 'စတင်လက်ကျန်' }]} />
        </div>
        <div className="space-y-2">
          <Label required>အရေအတွက် ({unitName})</Label>
          <NumberInput autoFocus min="1" value={quantity} aria-invalid={!!errors.quantity} onValueChange={(v) => { setQuantity(v); setErrors((p) => ({ ...p, quantity: false })) }} />
          {errors.quantity && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
        </div>
      </div>
      <div className="grid gap-4 sm:grid-cols-2">
        <div className="space-y-2"><Label>ရွေးထားသောယူနစ် ဝယ်ဈေး (၁ {unitName}အတွက် · ကျပ်)</Label><NumberInput allowDecimal min="0" value={effectiveUnitCost} onValueChange={(v) => { setUnitCost(v); setCostTouched(true) }} /></div>
        <div className="space-y-2"><Label>မှတ်ချက်</Label><Input value={note} onChange={(e) => setNote(e.target.value)} /></div>
      </div>
      {selectedProduct && (
        <div className="space-y-1 rounded bg-muted/50 px-3 py-2 text-sm">
          <p className="text-muted-foreground">ယခင် လက်ရှိ အခြေခံ ဝယ်ဈေး: {money(baseCost)} / ၁ {baseUnitName}</p>
          {quantity !== '' && (
            <>
              <p>စုစုပေါင်း ပြောင်းလဲ လက်ကျန် ({baseUnitName}): <strong>{totalBaseUnits} {baseUnitName}</strong>{conversion > 1 ? ` = ${quantity} ${unitName} × ${conversion} ${baseUnitName}` : ''}</p>
              <p>စုစုပေါင်း ဝယ်ဈေး: <strong>{money(totalCost)}</strong></p>
            </>
          )}
          {effectiveUnitCost !== '' && (
            <p>အသစ်ပြောင်းလဲမည့် အခြေခံ ဝယ်ဈေး: <strong title={resultingBaseCost}>{money(resultingBaseCost)}</strong> / ၁ {baseUnitName}{type !== 'out' ? ' (ပစ္စည်း၏ လက်ရှိ ဝယ်ဈေးအဖြစ် အပ်ဒိတ်ပြုလုပ်ပါမည်)' : ' (ထွက်ရှင်းမှုဖြစ်သဖြင့် ပစ္စည်း၏ ဝယ်ဈေးကို မပြောင်းပါ)'}</p>
          )}
        </div>
      )}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>မလုပ်တော့ပါ</Button>
        <Button type="submit" disabled={submitting}>{submitting ? 'သိမ်းနေသည်...' : 'သိမ်းမည်'}</Button>
      </DialogFooter>
    </form>
  )
}
