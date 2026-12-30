import { useCallback, useEffect, useState } from 'react'
import { Camera } from 'lucide-react'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NumberInput } from '@/components/ui/number-input'
import { Label } from '@/components/ui/label'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { SearchableSelect } from '@/components/ui/searchable-select'
import { api, productImageUrl } from '@/lib/api'
import { divideCostByInt, formatMmk, multiplyCostByInt } from '@/lib/money'
import { isProductFormBarcodeField } from '@/lib/product-form-keys'
import { compressImage } from '@/lib/imageCompress'
import { BarcodeScannerDialog } from '@/features/pos/components/BarcodeScannerDialog'
import { stockBreakdown, type Product } from '../hooks/useProducts'
type Values = any
type UnitRow = { key: string; unit_id: string; conversion_factor: string; selling_price: string; wholesale_price: string; purchase_price: string; barcode: string }

function initialUnitRows(initial?: Partial<Product>): UnitRow[] {
  return (initial?.product_units ?? []).map((pu, i) => ({
    key: String(pu.id ?? i),
    unit_id: String(pu.unit_id),
    conversion_factor: String(pu.conversion_factor ?? 1),
    selling_price: String(pu.selling_price ?? ''),
    wholesale_price: String(pu.wholesale_price ?? ''),
    purchase_price: pu.purchase_price != null ? String(pu.purchase_price) : '',
    barcode: initial?.barcodes?.find((b) => b.unit_id === pu.unit_id)?.barcode ?? '',
  }))
}

function cumulativeRowFactors(rows: UnitRow[]): Map<string, number> {
  const factors = new Map<string, number>()
  let factor = 1
  for (const row of rows) {
    const step = Number(row.conversion_factor)
    if (!Number.isInteger(step) || step < 1 || String(row.conversion_factor).trim() === '') break
    if (!row.unit_id) continue
    factor *= step
    factors.set(row.unit_id, factor)
  }
  return factors
}

function defaultStockUnit(rows: UnitRow[], baseUnitId: string): string {
  const factors = cumulativeRowFactors(rows)
  let bestId = baseUnitId
  let bestFactor = 1
  for (const row of rows) {
    const factor = row.unit_id ? factors.get(row.unit_id) : undefined
    if (row.unit_id && factor !== undefined && factor >= bestFactor) {
      bestFactor = factor
      bestId = row.unit_id
    }
  }
  return bestId
}

const money = (n: string | number | null | undefined) => `${formatMmk(n)} ကျပ်`

function BarcodeInputField({ value, onChange, onScan, ariaLabel }: { value: string; onChange: (v: string) => void; onScan: () => void; ariaLabel: string }) {
  return (
    <div className="flex gap-2">
      <Input data-barcode-field="true" value={value} aria-label={ariaLabel} onChange={(e) => onChange(e.target.value)} />
      <Button type="button" variant="outline" size="icon" onClick={onScan} aria-label={`Scan ${ariaLabel}`} title="Scan barcode with camera"><Camera className="size-4" /></Button>
    </div>
  )
}

export function ProductForm({ initial, title, submitLabel, loading, onCancel, onSubmit }: { initial?: Partial<Product>; title: string; submitLabel: string; loading?: boolean; onCancel: () => void; onSubmit: (v: Values) => Promise<void> }) {
  const [categories, setCategories] = useState<{ id: number; name: string }[]>([])
  const [units, setUnits] = useState<{ id: number; name: string }[]>([])
  const [unitRows, setUnitRows] = useState<UnitRow[]>(() => initialUnitRows(initial))
  const [imageFile, setImageFile] = useState<File | null>(null)
  const [preview, setPreview] = useState<string | null>(initial ? productImageUrl(initial as any) || null : null)
  const [form, setForm] = useState({
    name: initial?.name ?? '',
    category_id: initial?.category_id ? String(initial.category_id) : (initial?.category?.id ? String(initial.category.id) : ''),
    unit_id: initial?.unit_id ? String(initial.unit_id) : (initial?.unit?.id ? String(initial.unit.id) : ''),
    barcode: initial?.barcode ?? '',
    selling_price: String(initial?.selling_price ?? '0'),
    wholesale_price: String(initial?.wholesale_price ?? '0'),
    min_stock: String(initial?.min_stock ?? '0'),
    is_active: initial?.is_active ?? true,
  })
  const [stockUnitSelection, setStockUnitSelection] = useState<string>(() => defaultStockUnit(initialUnitRows(initial), initial?.unit_id ? String(initial.unit_id) : ''))
  const [stockUnitTouched, setStockUnitTouched] = useState(false)
  const [minStockUnitId, setMinStockUnitId] = useState<string>(() => initial?.unit_id ? String(initial.unit_id) : (initial?.unit?.id ? String(initial.unit.id) : ''))
  const [stockQty, setStockQty] = useState('')
  const [stockCost, setStockCost] = useState('0')
  const [overrideBaseCost, setOverrideBaseCost] = useState(false)
  const [manualBaseCost, setManualBaseCost] = useState('')
  const [conversionError, setConversionError] = useState(false)
  const [stockQtyError, setStockQtyError] = useState(false)
  const [errors, setErrors] = useState<Record<string, boolean>>({})
  const [scanTarget, setScanTarget] = useState<string | null>(null)

  useEffect(() => {
    Promise.all([api.get('/categories', { params: { all: 1 } }), api.get('/units', { params: { all: 1 } })]).then(([c, u]) => {
      setCategories(c.data.data || c.data); setUnits(u.data.data || u.data)
    })
  }, [])

  useEffect(() => {
    if (!imageFile) return
    const url = URL.createObjectURL(imageFile)
    setPreview(url)
    return () => URL.revokeObjectURL(url)
  }, [imageFile])

  const unitNameOf = (value: string) => value.startsWith('new:') ? value.slice(4) : (units.find((u) => String(u.id) === value)?.name ?? value)
  const baseName = form.unit_id.startsWith('new:') ? form.unit_id.slice(4) : (units.find((u) => String(u.id) === form.unit_id)?.name ?? 'အခြေခံယူနစ်')
  const stockOptions = [
    ...(form.unit_id ? [{ value: form.unit_id, label: baseName }] : []),
    ...unitRows.filter((r) => r.unit_id && r.unit_id !== form.unit_id).map((r) => ({
      value: r.unit_id,
      label: units.find((u) => String(u.id) === r.unit_id)?.name ?? (r.unit_id.startsWith('new:') ? r.unit_id.slice(4) : r.unit_id),
    })),
  ]
  const selectedStockUnitId = stockUnitTouched ? stockUnitSelection : defaultStockUnit(unitRows, form.unit_id)
  const stockUnitId = stockOptions.some((o) => o.value === selectedStockUnitId) ? selectedStockUnitId : defaultStockUnit(unitRows, form.unit_id)
  const stockUnitRow = unitRows.find((r) => r.unit_id === stockUnitId) ?? null
  const isBaseStockUnit = !stockUnitRow || stockUnitId === form.unit_id
  const conversion = isBaseStockUnit ? 1 : (cumulativeRowFactors(unitRows).get(stockUnitId) ?? 1)
  const stockUnitName = stockOptions.find((o) => o.value === stockUnitId)?.label ?? baseName
  const baseStock = stockQty === '' ? 0 : Math.floor(Number(stockQty) * conversion)
  const calculatedBaseCost = divideCostByInt(stockCost, conversion || 1)
  const effectiveBaseCost = overrideBaseCost ? (manualBaseCost === '' ? '0' : manualBaseCost) : calculatedBaseCost
  const minStockUnit = stockOptions.some((o) => o.value === minStockUnitId) ? minStockUnitId : form.unit_id
  const minStockConversion = minStockUnit === form.unit_id ? 1 : (cumulativeRowFactors(unitRows).get(minStockUnit) ?? 1)
  const minStockUnitName = stockOptions.find((o) => o.value === minStockUnit)?.label ?? baseName
  const minStockBase = form.min_stock === '' ? 0 : Math.floor(Number(form.min_stock) * minStockConversion)

  const set = useCallback((k: string, v: any) => {
    setForm((f) => ({ ...f, [k]: v }))
    setErrors((p) => ({ ...p, [k]: false }))
  }, [])

  const updateRow = useCallback((rowKey: string, k: keyof UnitRow, v: string) => {
    setUnitRows((rows) => rows.map((r) => r.key === rowKey ? { ...r, [k]: v } : r))
    if (k === 'conversion_factor') {
      setConversionError(!Number.isInteger(Number(v)) || Number(v) < 1)
    }
  }, [])

  const onScanDetected = useCallback((code: string) => {
    if (scanTarget === 'base') set('barcode', code)
    else if (scanTarget) updateRow(scanTarget, 'barcode', code)
    setScanTarget(null)
  }, [scanTarget, set, updateRow])

  const onScanOpenChange = useCallback((open: boolean) => {
    if (!open) setScanTarget(null)
  }, [])

  const changeBaseUnit = (v: string) => {
    set('unit_id', v)
    setUnitRows((rows) => rows.filter((r) => r.unit_id !== v))
    setStockUnitSelection(v)
    setStockUnitTouched(false)
    setMinStockUnitId(v)
  }

  const deleteUnit = async (value: string) => {
    if (!value || value.startsWith('new:')) return
    try {
      await api.delete(`/units/${value}`)
      setUnits((prev) => prev.filter((u) => String(u.id) !== value))
      if (form.unit_id === value) set('unit_id', '')
      setUnitRows((rows) => rows.map((r) => r.unit_id === value ? { ...r, unit_id: '' } : r))
      if (stockUnitId === value) {
        setStockUnitSelection(form.unit_id)
        setStockUnitTouched(false)
      }
      toast.success('ယူနစ် ဖျက်ပြီးပါပြီ')
    } catch (err: any) {
      toast.error(err.response?.data?.errors?.unit?.[0] || err.response?.data?.message || 'ယူနစ် ဖျက်၍မရပါ')
    }
  }

  return (
    <Card className="max-w-6xl">
      <CardHeader><CardTitle>{title}</CardTitle></CardHeader>
      <CardContent>
        <form className="space-y-4" onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey
            && e.target instanceof HTMLInputElement && e.target.type !== 'submit') {
            e.preventDefault()
            if (isProductFormBarcodeField(e.target)) return
            e.currentTarget.requestSubmit()
          }
        }} onSubmit={(e) => {
          e.preventDefault()
          const badConversion = unitRows.some((u) => u.unit_id && u.unit_id !== form.unit_id && (!String(u.conversion_factor).trim() || !Number.isInteger(Number(u.conversion_factor)) || Number(u.conversion_factor) < 1))
          const badStockQty = !initial && stockQty !== '' && (!Number.isInteger(Number(stockQty)) || Number(stockQty) < 0)
          setConversionError(badConversion)
          setStockQtyError(badStockQty)
          const next = {
            name: !form.name.trim(),
            unit_id: !form.unit_id,
            selling_price: !String(form.selling_price).trim(),
          }
          setErrors(next)
          if (badConversion || badStockQty || Object.values(next).some(Boolean)) return
          const barcodes = (initial?.barcodes ?? []).filter((b) => !b.unit_id).map((b) => b.barcode)
          const product_units = unitRows
            .filter((u) => u.unit_id && u.unit_id !== form.unit_id)
            .map((u) => ({
              unit_id: u.unit_id.startsWith('new:') ? u.unit_id.trim() : Number(u.unit_id),
              conversion_factor: Number(u.conversion_factor),
              selling_price: u.selling_price === '' ? null : Number(u.selling_price),
              wholesale_price: u.wholesale_price === '' ? null : Number(u.wholesale_price),
              purchase_price: u.purchase_price.trim() === '' ? null : u.purchase_price.trim(),
              barcode: u.barcode.trim() || null,
            }))
          const payload: Values = {
            ...form,
            category_id: form.category_id || null,
            unit_id: form.unit_id.startsWith('new:') ? form.unit_id.trim() : Number(form.unit_id),
            selling_price: Number(form.selling_price),
            wholesale_price: Number(form.wholesale_price),
            stock: initial ? Number(initial.stock ?? 0) : baseStock,
            purchase_price: initial ? String(initial.purchase_price ?? '0') : effectiveBaseCost.trim(),
            min_stock: minStockBase,
            ...(initial ? {} : {
              restock_unit_id: stockUnitId.startsWith('new:') ? stockUnitId.trim() : Number(stockUnitId),
              ...(stockCost.trim() === '' ? {} : { restock_cost: stockCost.trim() }),
              ...(stockQty === '' ? {} : { restock_quantity: Number(stockQty) }),
              base_cost_overridden: overrideBaseCost,
            }),
            barcodes,
            product_units,
          }
          if (imageFile) {
            const fd = new FormData()
            for (const [k, v] of Object.entries(payload)) {
              if (k === 'product_units') {
                fd.append(k, JSON.stringify(v))
              } else if (Array.isArray(v)) {
                v.forEach((item) => fd.append(`${k}[]`, String(item ?? '')))
              } else {
                fd.append(k, v === null || v === undefined ? '' : typeof v === 'boolean' ? (v ? '1' : '0') : String(v))
              }
            }
            fd.append('image', imageFile)
            void onSubmit(fd)
          } else {
            void onSubmit(payload)
          }
        }} noValidate>
          <div className="space-y-2">
            <Label required>ပစ္စည်းအမည်</Label>
            <Input value={form.name} aria-invalid={!!errors.name} onChange={(e) => set('name', e.target.value)} />
            {errors.name && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
          </div>
          <div className="grid gap-4 sm:grid-cols-2">
            <div className="space-y-2"><Label>အမျိုးအစား</Label><SearchableSelect value={form.category_id} onChange={(v) => set('category_id', v)} placeholder="မရွေးပါ" options={[{ value: '', label: 'မရွေးပါ' }, ...categories.map((c) => ({ value: String(c.id), label: c.name }))]} /></div>
            <div className="space-y-2">
              <Label required>အရောင်းယူနစ် (အသေးဆုံး / လက်ကျန်တွက်ယူနစ်)</Label>
              <SearchableSelect value={form.unit_id} onChange={changeBaseUnit} placeholder="ရွေးချယ်ပါ သို့မဟုတ် အသစ်ရိုက်ပါ" invalid={!!errors.unit_id} searchable allowCreate onDelete={deleteUnit} options={[{ value: '', label: 'ရွေးချယ်ပါ' }, ...units.map((u) => ({ value: String(u.id), label: u.name })), ...(form.unit_id.startsWith('new:') ? [{ value: form.unit_id, label: form.unit_id.slice(4) }] : [])]} />
              {errors.unit_id && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
            </div>
          </div>
          <div className="grid gap-4 sm:grid-cols-2">
            <div className="space-y-2"><Label>ဘားကုဒ်</Label><BarcodeInputField value={form.barcode} ariaLabel="ဘားကုဒ်" onChange={(v) => set('barcode', v)} onScan={() => setScanTarget('base')} /></div>
            <div className="space-y-2"><Label>ကုန်ပစ္စည်းကုဒ်</Label><Input value={initial?.sku ?? ''} readOnly disabled placeholder="အလိုအလျောက် ဖန်တီးပါမည်" /></div>
          </div>
          <div className="grid gap-4 sm:grid-cols-2">
            <div className="space-y-2">
              <Label required>လက်လီဈေး ({baseName})</Label>
              <NumberInput min="0" value={form.selling_price} aria-invalid={!!errors.selling_price} onValueChange={(v) => set('selling_price', v)} />
              {errors.selling_price && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
            </div>
            <div className="space-y-2"><Label>လက်ကားဈေး ({baseName})</Label><NumberInput min="0" value={form.wholesale_price} onValueChange={(v) => set('wholesale_price', v)} /></div>
          </div>
          <div className="space-y-3 rounded-md border p-3">
            <div className="flex items-center justify-between">
              <div>
                <Label>အပိုရောင်းယူနစ်များ (ရွေးချယ်စရာ)</Label>
                <p className="text-xs text-muted-foreground">ပြောင်းလဲနှုန်းကို အရင်ယူနစ်ကို အခြေခံ၍ သတ်မှတ်ပါ (ဥပမာ ပုလင်း → ဖာကတ် ၁၂ → ကတ် ၁၀ = ၁၂၀ ပုလင်း)။ လက်လီ/လက်ကားဈေး၊ ဘားကုဒ်လည်း သတ်မှတ်နိုင်ပါသည်</p>
              </div>
              <Button type="button" variant="outline" size="sm" onClick={() => setUnitRows((rows) => [...rows, { key: crypto.randomUUID(), unit_id: '', conversion_factor: '', selling_price: '', wholesale_price: '', purchase_price: '', barcode: '' }])}>+ ယူနစ်ထည့်ပါ</Button>
            </div>
              {unitRows.map((row, index) => {
                const used = unitRows.filter((r) => r.key !== row.key).map((r) => r.unit_id)
                const options = units.filter((u) => String(u.id) !== form.unit_id && !used.includes(String(u.id))).map((u) => ({ value: String(u.id), label: u.name }))
                if (row.unit_id.startsWith('new:') && !options.some((o) => o.value === row.unit_id)) options.push({ value: row.unit_id, label: row.unit_id.slice(4) })
                const previousName = index === 0 ? baseName : unitNameOf(unitRows[index - 1].unit_id || '')
                const currentName = row.unit_id ? unitNameOf(row.unit_id) : 'ယူနစ်'
                const cumulative = cumulativeRowFactors(unitRows).get(row.unit_id) ?? 0
                const step = Number(row.conversion_factor)
                return (
                  <div key={row.key} className="grid gap-2 rounded border p-2 sm:grid-cols-[1fr_1fr_1fr_1fr_1fr_1fr_auto] sm:items-end">
                    <div className="space-y-1"><Label>ယူနစ် {index + 1}</Label><SearchableSelect value={row.unit_id} onChange={(v) => updateRow(row.key, 'unit_id', v)} placeholder="ရွေးချယ်ပါ သို့မဟုတ် အသစ်ရိုက်ပါ" searchable allowCreate onDelete={deleteUnit} options={[{ value: '', label: 'ရွေးချယ်ပါ' }, ...options]} /></div>
                    <div className="space-y-1">
                      <Label>ပြောင်းလဲနှုန်း ({previousName})</Label>
                      <NumberInput min="1" placeholder="၁ နှင့်အထက်" value={row.conversion_factor} aria-invalid={conversionError} onValueChange={(v) => updateRow(row.key, 'conversion_factor', v)} />
                      <p className="text-xs text-muted-foreground">၁ {currentName} = {step || '?'} {previousName}{cumulative > step && step >= 1 ? ` · ${cumulative} ${baseName}` : ''}</p>
                    </div>
                    <div className="space-y-1"><Label>လက်လီဈေး (ယူနစ်)</Label><NumberInput min="0" placeholder="အခြေခံဈေး" value={row.selling_price} onValueChange={(v) => updateRow(row.key, 'selling_price', v)} /></div>
                    <div className="space-y-1"><Label>လက်ကားဈေး (ယူနစ်)</Label><NumberInput min="0" placeholder="မသတ်မှတ်ပါ" value={row.wholesale_price} onValueChange={(v) => updateRow(row.key, 'wholesale_price', v)} /></div>
                    <div className="space-y-1"><Label>ဝယ်ဈေး (ယူနစ်)</Label><NumberInput allowDecimal min="0" placeholder="အလိုအလျောက်" value={row.purchase_price} onValueChange={(v) => updateRow(row.key, 'purchase_price', v)} /></div>
                    <div className="space-y-1"><Label>ဘားကုဒ် (ယူနစ်)</Label><BarcodeInputField value={row.barcode} ariaLabel={`ဘားကုဒ် (ယူနစ် ${index + 1})`} onChange={(v) => updateRow(row.key, 'barcode', v)} onScan={() => setScanTarget(row.key)} /></div>
                    <Button type="button" variant="ghost" size="sm" onClick={() => setUnitRows((rows) => rows.filter((r) => r.key !== row.key))}>ဖယ်ရှား</Button>
                  </div>
                )
              })}
            {conversionError && <p className="text-xs text-destructive">ပြောင်းလဲနှုန်း ၁ နှင့်အထက် ဂဏန်းဖြစ်ရပါမည်</p>}
          </div>
          <div className="space-y-2">
            <Label>အနည်းဆုံးလက်ကျန်</Label>
            <div className="grid gap-2 sm:grid-cols-[1fr_200px]">
              <NumberInput min="0" value={form.min_stock} onValueChange={(v) => set('min_stock', v)} />
              <SearchableSelect value={minStockUnit || form.unit_id} onChange={setMinStockUnitId} placeholder="ယူနစ်" options={stockOptions} />
            </div>
            {minStockUnit && minStockUnit !== form.unit_id && form.min_stock !== '' && (
              <p className="text-xs text-muted-foreground">{form.min_stock} {minStockUnitName} × {minStockConversion} {baseName} = {minStockBase} {baseName}</p>
            )}
          </div>
          <div className="space-y-3 rounded-md border p-3">
            <Label>စတင်လက်ကျန် (Opening Stock)</Label>
            {initial ? (
              <div className="space-y-2 text-sm">
                <p className="text-xs text-muted-foreground">လက်ရှိ: {stockBreakdown(initial as Product, Number(initial.stock ?? 0))} · လက်ကျန်နှင့် မှတ်တမ်းကို လက်ကျန်ပြင်ဆင်ရန် မှသာ ပြင်ဆင်ပါ</p>
                <div className="space-y-1 rounded bg-muted/50 px-3 py-2">
                  <p>လက်ရှိ အခြေခံ ဝယ်ဈေး: <strong title={String(initial.purchase_price ?? '0')}>{money(String(initial.purchase_price ?? '0'))}</strong>{initial.unit?.name ? ` / ၁ ${initial.unit.name}` : ''}</p>
                  {unitRows.filter((r) => r.unit_id && r.unit_id !== form.unit_id).map((row) => {
                    const factor = cumulativeRowFactors(unitRows).get(row.unit_id) ?? 1
                    const pu = initial.product_units?.find((x) => String(x.unit_id) === row.unit_id)
                    const cost = row.purchase_price.trim() !== '' ? row.purchase_price : multiplyCostByInt(String(initial.purchase_price ?? '0'), factor)
                    const name = pu?.unit?.name ?? unitNameOf(row.unit_id)
                    return <p key={row.key} className="text-muted-foreground">လက်ရှိ {name} ဝယ်ဈေး: <strong className="text-foreground">{money(cost)}</strong> / ၁ {name}</p>
                  })}
                </div>
              </div>
            ) : (
              <>
                <p className="text-xs text-muted-foreground">ဝယ်ယူသည့် ယူနစ်ဖြင့် အရေအတွက်နှင့် ဝယ်ဈေး ထည့်ပါ။ {baseName} အဖြစ် ပြောင်း၍ သိမ်းပါမည်။</p>
                <div className="grid gap-4 sm:grid-cols-3">
                  <div className="space-y-1">
                    <Label>ယူနစ်</Label>
                    <SearchableSelect value={stockUnitId || form.unit_id} onChange={(v) => { setStockUnitSelection(v); setStockUnitTouched(true) }} placeholder="ရွေးချယ်ပါ" options={stockOptions} />
                    {!isBaseStockUnit && <p className="text-xs text-muted-foreground">၁ {stockUnitName} = {conversion || 1} {baseName}</p>}
                  </div>
                  <div className="space-y-1">
                    <Label>အရေအတွက် ({stockUnitName})</Label>
                    <NumberInput min="0" value={stockQty} aria-invalid={stockQtyError} onValueChange={(v) => { setStockQty(v); setStockQtyError(false) }} />
                    {stockQtyError && <p className="text-xs text-destructive">အရေအတွက် ဂဏန်းအပြည့်ဖြစ်ရပါမည်</p>}
                  </div>
                  <div className="space-y-1">
                    <Label>ဝယ်ဈေး (၁ {stockUnitName}အတွက်)</Label>
                    <NumberInput allowDecimal min="0" value={stockCost} onValueChange={setStockCost} />
                  </div>
                </div>
                <div className="space-y-1 rounded bg-muted/50 px-3 py-2 text-sm">
                  <p>စုစုပေါင်း လက်ကျန် ({baseName}): <strong>{baseStock} {baseName}</strong>{!isBaseStockUnit && stockQty !== '' ? ` = ${stockQty} ${stockUnitName} × ${conversion || 1} ${baseName}` : ''}</p>
                  <p>အခြေခံ ဝယ်ဈေး ({baseName}): <strong title={effectiveBaseCost}>{money(effectiveBaseCost)}</strong>{!isBaseStockUnit ? ` = ${money(stockCost || '0')} / ၁ ${stockUnitName} ÷ ${conversion || 1} ${baseName}` : ''}{overrideBaseCost ? ' (ကိုယ်တိုင် သတ်မှတ်)' : ''}</p>
                </div>
                <label className="flex items-center gap-2 text-xs text-muted-foreground"><input type="checkbox" checked={overrideBaseCost} onChange={(e) => { setOverrideBaseCost(e.target.checked); if (e.target.checked) setManualBaseCost(calculatedBaseCost) }} />အခြေခံ ဝယ်ဈေးကို ကိုယ်တိုင် သတ်မှတ်မည်</label>
                {overrideBaseCost && (
                  <div className="grid gap-2 sm:grid-cols-[200px_auto] sm:items-end">
                    <div className="space-y-1">
                      <Label>အခြေခံ ဝယ်ဈေး ({baseName})</Label>
                      <NumberInput allowDecimal min="0" value={manualBaseCost} onValueChange={setManualBaseCost} />
                    </div>
                    <Button type="button" variant="link" size="sm" className="h-auto justify-start p-0" onClick={() => { setOverrideBaseCost(false); setManualBaseCost('') }}>အလိုအလျောက် ပြန်တွက်ရန်</Button>
                  </div>
                )}
              </>
            )}
          </div>
          <div className="space-y-2">
            <Label>ပစ္စည်းပုံ</Label>
            <div className="flex items-center gap-4">
              {preview && <img src={preview.startsWith("blob:") || preview.startsWith("data:") ? preview : preview} alt={form.name} className="size-20 rounded-md border object-cover" />}
              <Input type="file" accept="image/*" className="max-w-sm" onChange={async (e) => { const f = e.target.files?.[0]; if (f) setImageFile(await compressImage(f)) } } />
            </div>
          </div>
          <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={form.is_active} onChange={(e) => set('is_active', e.target.checked)} />အသုံးပြုမည်</label>
          <div className="flex gap-2">
            <Button type="button" variant="outline" onClick={onCancel} disabled={loading}>မပြုလုပ်တော့ပါ</Button>
            <Button type="submit" disabled={loading}>{loading ? 'သိမ်းနေသည်...' : submitLabel}</Button>
          </div>
        </form>
        <BarcodeScannerDialog open={scanTarget !== null} onOpenChange={onScanOpenChange} onDetected={onScanDetected} />
      </CardContent>
    </Card>
  )
}
