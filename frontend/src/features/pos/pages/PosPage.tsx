import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { toast } from 'sonner'
import { Camera, Minus, Plus, ScanLine, Trash2 } from 'lucide-react'
import { api, productImageUrl } from '@/lib/api'
import { useDebounce } from '@/hooks/useDebounce'
import { getPrinterConfig, isNativePrinting, printReceiptJob, printerErrorMessage } from '@/lib/printer'
import { receiptDataFromSale, renderReceiptPngBase64 } from '@/lib/receipt' 
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NumberInput } from '@/components/ui/number-input'
import { Label } from '@/components/ui/label'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { SearchableSelect } from '@/components/ui/searchable-select'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { conversionForUnit, stockBreakdown, type Product } from '@/features/products/hooks/useProducts'
import { BarcodeScannerDialog } from '../components/BarcodeScannerDialog'
import { paymentMethods } from '@/features/sales/hooks/useSales'
import type { Customer } from '@/features/customers/hooks/useCustomers'

type UnitOption = { unit_id: number; unit_name: string; selling_price: number; wholesale_price: number | null; conversion: number }
type CartLine = { key: string; product: Product; option: UnitOption; quantity: number }

const money = (n: number | string) => Number(n).toLocaleString() + ' ကျပ်'

const appliedPrice = (opt: UnitOption, saleType: 'retail' | 'wholesale') => {
  if (saleType === 'wholesale' && opt.wholesale_price && opt.wholesale_price > 0) return opt.wholesale_price
  return opt.selling_price
}
const isWholesaleFallback = (opt: UnitOption) => !opt.wholesale_price || opt.wholesale_price <= 0

const unitOptions = (p: Product): UnitOption[] => {
  const base: UnitOption = {
    unit_id: Number(p.unit_id ?? p.unit?.id ?? 0),
    unit_name: p.unit?.name ?? '',
    selling_price: Number(p.selling_price),
    wholesale_price: p.wholesale_price ? Number(p.wholesale_price) : null,
    conversion: 1,
  }
  const extras = (p.product_units ?? [])
    .filter((u) => Number(u.unit_id) !== base.unit_id)
    .map((u) => ({
      unit_id: Number(u.unit_id),
      unit_name: u.unit?.name ?? '',
      selling_price: Number(u.selling_price ?? p.selling_price),
      wholesale_price: u.wholesale_price != null ? Number(u.wholesale_price) : (p.wholesale_price ? Number(p.wholesale_price) : null),
      conversion: conversionForUnit(p, u.unit_id),
    }))
  return [base, ...extras]
}

export function PosPage() {
  const navigate = useNavigate()
  const searchRef = useRef<HTMLInputElement>(null)
  const [search, setSearch] = useState('')
  const [scanOpen, setScanOpen] = useState(false)
  const debounced = useDebounce(search, 300)
  const [products, setProducts] = useState<Product[]>([])
  const [loadingProducts, setLoadingProducts] = useState(false)
  const [customers, setCustomers] = useState<Customer[]>([])
  const [cart, setCart] = useState<CartLine[]>([])
  const [saleType, setSaleType] = useState<'retail' | 'wholesale'>('retail')
  const [checkoutOpen, setCheckoutOpen] = useState(false)
  const [customerId, setCustomerId] = useState('')
  const [discount, setDiscount] = useState('0')
  const [paid, setPaid] = useState('')
  const [paidTouched, setPaidTouched] = useState(false)
  const [method, setMethod] = useState('cash')
  const [splitEnabled, setSplitEnabled] = useState(false)
  const [splitPayments, setSplitPayments] = useState<{ method: string; amount: string }[]>([{ method: 'cash', amount: '' }])
  const [note, setNote] = useState('')
  const [submitting, setSubmitting] = useState(false)
  const [errors, setErrors] = useState<{ paid?: boolean; payment?: string }>({})

  const focusSearch = useCallback(() => searchRef.current?.focus(), [])

  useEffect(() => { focusSearch() }, [focusSearch])

  useEffect(() => {
    api.get('/customers', { params: { all: 1 } }).then((r) => setCustomers(r.data.data || r.data || [])).catch(() => undefined)
  }, [])

  const loadProducts = useCallback(async () => {
    setLoadingProducts(true)
    try {
      const { data } = await api.get('/products', {
        params: { search: debounced || undefined, status: 'active', sort: 'name', dir: 'asc', per_page: 30 },
      })
      setProducts(data.data || [])
    } finally { setLoadingProducts(false) }
  }, [debounced])

  useEffect(() => { void loadProducts() }, [loadProducts])

  const createCustomer = async (name: string): Promise<string | null> => {
    const trimmed = name.trim()
    if (!trimmed) return null
    try {
      const { data } = await api.post('/customers', { name: trimmed })
      setCustomers((prev) => [...prev, data])
      return String(data.id)
    } catch (err: any) {
      toast.error(err.response?.data?.errors?.name?.[0] || err.response?.data?.message || 'ဖောက်သည် ဖန်တီး၍မရပါ')
      return null
    }
  }

  const usedBaseOutside = (lines: CartLine[], productId: number, exceptKey?: string) =>
    lines.filter((l) => l.product.id === productId && l.key !== exceptKey)
      .reduce((sum, l) => sum + l.quantity * l.option.conversion, 0)

  const addToCart = (product: Product, option?: UnitOption) => {
    setErrors((p) => ({ ...p, payment: undefined }))
    const chosen = option ?? unitOptions(product)[0]
    const key = `${product.id}:${chosen.unit_id}`
    if (usedBaseOutside(cart, product.id) + chosen.conversion > Number(product.stock)) {
      toast.error(`လက်ကျန်မလုံလောက်ပါ: ${product.name}`)
      return
    }
    setCart((prev) => {
      const existing = prev.find((l) => l.key === key)
      if (existing) return prev.map((l) => l.key === key ? { ...l, quantity: l.quantity + 1 } : l)
      return [...prev, { key, product, option: chosen, quantity: 1 }]
    })
    focusSearch()
  }

  const changeQty = (key: string, delta: number) => {
    const line = cart.find((l) => l.key === key)
    if (!line) return
    const next = line.quantity + delta
    if (next <= 0) {
      setCart((prev) => prev.filter((l) => l.key !== key))
      return
    }
    const availableBase = Number(line.product.stock) - usedBaseOutside(cart, line.product.id, key)
    if (next * line.option.conversion > availableBase) {
      toast.error(`လက်ကျန်မလုံလောက်ပါ: ${line.product.name}`)
      return
    }
    setCart((prev) => prev.map((l) => l.key === key ? { ...l, quantity: next } : l))
  }

  const changeUnit = (key: string, newUnitId: number) => {
    const line = cart.find((l) => l.key === key)
    if (!line) return
    const nextOption = unitOptions(line.product).find((o) => o.unit_id === newUnitId)
    if (!nextOption || nextOption.unit_id === line.option.unit_id) return
    setErrors((p) => ({ ...p, payment: undefined }))
    const otherLines = cart.filter((l) => l.key !== key)
    const availableBase = Number(line.product.stock) - usedBaseOutside(cart, line.product.id, key)
    const maxQty = Math.floor(availableBase / nextOption.conversion)
    if (maxQty < 1) {
      toast.error(`လက်ကျန်မလုံလောက်ပါ: ${line.product.name}`)
      return
    }
    const nextQty = Math.min(Math.max(1, Math.round(line.quantity * line.option.conversion / nextOption.conversion)), maxQty)
    const nextKey = `${line.product.id}:${nextOption.unit_id}`
    const existing = otherLines.find((l) => l.key === nextKey)
    if (existing) {
      if (existing.quantity + nextQty > maxQty) {
        toast.error(`လက်ကျန်မလုံလောက်ပါ: ${line.product.name}`)
        return
      }
      setCart(otherLines.map((l) => l.key === nextKey ? { ...l, quantity: l.quantity + nextQty } : l))
      return
    }
    setCart([...otherLines, { ...line, key: nextKey, option: nextOption, quantity: nextQty }])
  }

  const onBarcodeScan = async (code: string) => {
    setSearch(code)
    // lookup directly
    let matched: Product | undefined
    let matchedOption: UnitOption | undefined
    try {
      const { data } = await api.get(`/products-barcode/${encodeURIComponent(code)}`)
      if (data?.id) { matched = data as Product; if (data.matched_unit) matchedOption = data.matched_unit as UnitOption }
    } catch { matched = undefined }
    if (!matched) {
      const lower = code.toLowerCase()
      const matches = products.filter((p) => [p.name, p.sku, p.barcode, ...(p.barcodes ?? []).map((b) => b.barcode)].some((v) => v?.toLowerCase() === lower))
      if (matches.length === 1) { matched = matches[0]; const barcodeRow = matched.barcodes?.find((b) => b.barcode?.toLowerCase() === lower); matchedOption = unitOptions(matched).find((o) => o.unit_id === (barcodeRow?.unit_id ?? matched?.unit_id)) }
    }
    if (matched) { addToCart(matched, matchedOption); toast.success(`${matched.name}${matchedOption?.unit_name ? ` (${matchedOption.unit_name})` : ''} ထည့်ပြီး`); setSearch('') } else { toast.error('ဘားကုဒ်နှင့် ပစ္စည်း မတွေ့ရှိပါ') }
    focusSearch()
  }

  const onBarcodeEnter = async () => {
    const code = search.trim()
    if (!code) return
    let matched: Product | undefined
    let matchedOption: UnitOption | undefined
    try {
      const { data } = await api.get(`/products-barcode/${encodeURIComponent(code)}`)
      if (data?.id) {
        matched = data as Product
        if (data.matched_unit) matchedOption = data.matched_unit as UnitOption
      }
    } catch {
      matched = undefined
    }
    if (!matched) {
      const lower = code.toLowerCase()
      const matches = products.filter((p) =>
        [p.name, p.sku, p.barcode, ...(p.barcodes ?? []).map((b) => b.barcode)].some((v) => v?.toLowerCase() === lower),
      )
      if (matches.length === 1) {
        matched = matches[0]
        const barcodeRow = matched.barcodes?.find((b) => b.barcode?.toLowerCase() === lower)
        matchedOption = unitOptions(matched).find((o) => o.unit_id === (barcodeRow?.unit_id ?? matched?.unit_id))
      }
    }
    if (matched) {
      addToCart(matched, matchedOption)
      toast.success(`${matched.name}${matchedOption?.unit_name ? ` (${matchedOption.unit_name})` : ''} ထည့်ပြီး`)
      setSearch('')
    } else {
      toast.error('ဘားကုဒ်နှင့် ပစ္စည်း မတွေ့ရှိပါ')
    }
    focusSearch()
  }

  const subtotal = useMemo(() => cart.reduce((sum, l) => sum + appliedPrice(l.option, saleType) * l.quantity, 0), [cart, saleType])
  const discountAmount = Math.max(0, Number(discount || 0))
  const grandTotal = Math.max(0, subtotal - Math.min(discountAmount, subtotal))
  const splitPaidAmount = splitEnabled
    ? splitPayments.reduce((sum, p) => sum + Math.max(0, Number(p.amount || 0)), 0)
    : 0
  const effectivePaid = splitEnabled
    ? String(splitPaidAmount)
    : (method === 'credit' ? '0' : (paidTouched ? paid : String(grandTotal)))
  const paidAmount = splitEnabled ? Math.min(splitPaidAmount, grandTotal) : Math.max(0, Number(effectivePaid || 0))
  const dueAmount = Math.max(0, grandTotal - paidAmount)
  const changeAmount = splitEnabled ? Math.max(0, splitPaidAmount - grandTotal) : Math.max(0, paidAmount - grandTotal)
  const selectedCustomer = customers.find((c) => String(c.id) === customerId)
  const overCreditLimit = !!selectedCustomer
    && Number(selectedCustomer.credit_limit) > 0
    && Number(selectedCustomer.outstanding_balance) + dueAmount > Number(selectedCustomer.credit_limit)

  const updateSplit = (index: number, patch: Partial<{ method: string; amount: string }>) => {
    setSplitPayments((prev) => prev.map((p, i) => i === index ? { ...p, ...patch } : p))
    setErrors((p) => ({ ...p, paid: false, payment: undefined }))
  }

  const onSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    const next: typeof errors = {
      paid: splitEnabled
        ? splitPayments.some((p) => !String(p.amount).trim() || Number(p.amount) <= 0)
        : (method !== 'credit' && !String(effectivePaid).trim()),
    }
    if (discountAmount > subtotal) next.payment = 'လျှော့ဈေး စုစုပေါင်းထက် ပိုနေပါသည်'
    else if ((!splitEnabled && method === 'credit') && !customerId) next.payment = 'အကြွေးရောင်းရန် ဖောက်သည် ရွေးချယ်ပါ'
    else if (!customerId && dueAmount > 0) next.payment = 'လျှောက်လာဖောက်သည်အတွက် ငွေပေးချေမှု မလုံလောက်ပါ'
    else if (overCreditLimit) next.payment = 'အကြွေးကန့်သတ်ချက် ကျော်လွန်နေပါသည်'
    else {
      const short = cart.find((l) => l.quantity * l.option.conversion > Number(l.product.stock))
      if (short) next.payment = `လက်ကျန်မလုံလောက်ပါ: ${short.product.name}`
    }
    setErrors(next)
    if (Object.values(next).some(Boolean)) return

    setSubmitting(true)
    try {
      const payload: Record<string, unknown> = {
        customer_id: customerId ? Number(customerId) : null,
        payment_method: splitEnabled ? (dueAmount > 0 ? 'credit' : splitPayments[0].method) : method,
        discount_amount: discountAmount,
        paid_amount: paidAmount,
        note: note.trim() || null,
        sale_type: saleType,
        items: cart.map((l) => ({
          product_id: l.product.id,
          unit_id: l.option.unit_id,
          quantity: l.quantity,
          unit_price: appliedPrice(l.option, saleType),
        })),
      }
      if (splitEnabled) {
        payload.payments = splitPayments.map((p) => ({ method: p.method, amount: Number(p.amount) }))
      }
      const { data } = await api.post('/sales', payload)
      toast.success(`ရောင်းချပြီးပါပြီ · ${data.invoice_no}`)
      const completedSale = data
      setCart([])
      setCustomerId('')
      setDiscount('0')
      setPaid('')
      setPaidTouched(false)
      setMethod('cash')
      setSplitEnabled(false)
      setSplitPayments([{ method: 'cash', amount: '' }])
      setNote('')
      setErrors({})
      setCheckoutOpen(false)

      if (isNativePrinting()) {
        void (async () => {
          try {
            const config = await getPrinterConfig()
            if (!config.autoPrintAfterSale) return
            const [shopRes, saleRes] = await Promise.all([
              api.get('/settings/receipt').catch(() => null),
              api.get(`/sales/${completedSale.id}`).catch(() => null),
            ])
            const saleForPrint = saleRes?.data ?? completedSale
            const shop = shopRes?.data?.data ?? {}
            const receipt = receiptDataFromSale(saleForPrint, { ...shop, receipt_footer: config.receiptFooter || shop.receipt_footer })
            const rasterBase64 = await renderReceiptPngBase64(receipt, config)
            const result = await printReceiptJob({
              rasterBase64,
              cut: true,
              feedLines: 3,
              copies: config.copies,
              jobId: `sale-${completedSale.id}`,
            })
            if (result.ok) toast.success('Receipt printed')
            else toast.error(`Sale saved, but printing failed: ${result.message}`)
          } catch (err: unknown) {
            toast.error(`Sale saved, but printing failed: ${printerErrorMessage(err)}`)
          }
        })()
      }

      navigate(`/sales/${completedSale.id}`)
    } catch (err: any) {
      const message = err.response?.data?.errors?.items?.[0]
        || err.response?.data?.errors?.discount_amount?.[0]
        || err.response?.data?.errors?.customer_id?.[0]
        || err.response?.data?.errors?.payments?.[0]
        || err.response?.data?.message
        || 'ရောင်းချ၍မရပါ'
      toast.error(message)
    } finally { setSubmitting(false) }
  }

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ရောင်းချမည်' }]} />
      <PageHeader title="ရောင်းချမည်" description="ပစ္စည်းရွေးချယ်၍ ချက်ချင်း ဘောက်ချာထုတ်ပါ" />

      <div className="grid gap-5 md:grid-cols-[minmax(0,1fr)_20rem] xl:grid-cols-[minmax(0,1fr)_24rem]">
        <Card>
          <CardHeader className="pb-3">
            <CardTitle>ပစ္စည်းရွေးချယ်ရန်</CardTitle>
          </CardHeader>
          <CardContent className="space-y-4">
            <div className="flex gap-2">
              <div className="relative flex-1">
                <ScanLine className="pointer-events-none absolute left-3 top-3 size-4 text-muted-foreground" />
                <Input ref={searchRef} className="pl-9" value={search} onChange={(e) => setSearch(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); void onBarcodeEnter() } }} placeholder="ပစ္စည်းအမည် သို့မဟုတ် ဘားကုဒ်ရိုက်ထည့်ပါ..." />
              </div>
              <Button type="button" variant="outline" onClick={() => setScanOpen(true)}><Camera className="mr-2 size-4" />Scan</Button>
            </div>
            {loadingProducts && <p className="text-sm text-muted-foreground">ခဏစောင့်ပါ...</p>}
            <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
              {!loadingProducts && products.map((p) => {
                const options = unitOptions(p)
                const base = options[0]
                const extras = options.slice(1)
                const usedBase = cart.filter((l) => l.product.id === p.id).reduce((sum, l) => sum + l.quantity * l.option.conversion, 0)
                const remainingBase = Math.max(0, Number(p.stock) - usedBase)
                const soldOut = remainingBase < base.conversion
                return (
                  <div key={p.id} className="rounded-lg border bg-background p-3">
                    <button type="button" disabled={soldOut} onClick={() => addToCart(p, base)}
                      className="flex w-full items-center gap-3 text-start disabled:cursor-not-allowed disabled:opacity-50">
                      {productImageUrl(p) ? <img src={productImageUrl(p)} alt={p.name} className="size-12 shrink-0 rounded-md border object-cover" /> : <div className="flex size-12 shrink-0 items-center justify-center rounded-md bg-muted text-xs text-muted-foreground">ပုံ</div>}
                      <div className="min-w-0 flex-1">
                        <p className="truncate text-sm font-medium">{p.name}</p>
                        <p className="text-sm font-semibold text-primary">{money(base.selling_price)}{base.unit_name ? <span className="text-xs font-normal text-muted-foreground"> / {base.unit_name}</span> : null}</p>
                        <p className="text-xs text-muted-foreground">လက်ကျန် {stockBreakdown(p, remainingBase)}</p>
                      </div>
                    </button>
                    {extras.length > 0 && (
                      <div className="mt-2 flex flex-wrap gap-1.5 border-t pt-2">
                        {extras.map((opt) => {
                          const available = Math.floor(remainingBase / opt.conversion)
                          return (
                            <button key={opt.unit_id} type="button" disabled={available < 1}
                              onClick={() => addToCart(p, opt)}
                              className="rounded-md border bg-muted/40 px-2 py-1 text-xs transition-colors hover:border-primary hover:bg-primary/5 disabled:cursor-not-allowed disabled:opacity-50">
                              {opt.unit_name} · {money(opt.selling_price)} <span className="text-muted-foreground">({available})</span>
                            </button>
                          )
                        })}
                      </div>
                    )}
                  </div>
                )
              })}
            </div>
            {!loadingProducts && products.length === 0 && <p className="py-8 text-center text-sm text-muted-foreground">ပစ္စည်း မတွေ့ရှိပါ</p>}
          </CardContent>
        </Card>

        <Card className="h-fit">
          <CardHeader className="pb-3 flex flex-row items-center justify-between"><CardTitle>ရောင်းချစာရင်း</CardTitle><div className="flex gap-1"><Button size="sm" variant={saleType === 'retail' ? 'default' : 'outline'} onClick={() => setSaleType('retail')}>လက်လီ</Button><Button size="sm" variant={saleType === 'wholesale' ? 'default' : 'outline'} onClick={() => setSaleType('wholesale')}>လက်ကား</Button></div></CardHeader>
          <CardContent className="space-y-4">
            <div className="max-h-72 space-y-2 overflow-y-auto">
              {cart.length === 0 && <p className="py-6 text-center text-sm text-muted-foreground">ပစ္စည်း မရွေးချယ်ရသေးပါ</p>}
              {cart.map((l) => {
                const options = unitOptions(l.product)
                return (
                  <div key={l.key} className="space-y-2 rounded-md border p-2">
                    <div className="flex items-center gap-2">
                      <div className="min-w-0 flex-1">
                        <p className="truncate text-sm font-medium">{l.product.name}</p>
                        <p className="text-xs text-muted-foreground">{money(appliedPrice(l.option, saleType))}{l.option.unit_name ? ` / ${l.option.unit_name}` : ''}{l.option.conversion > 1 ? ` (=${l.option.conversion} ${l.product.unit?.name ?? ''})` : ''}</p>
                        {saleType === 'wholesale' && isWholesaleFallback(l.option) && <p className="text-xs text-amber-600">လက်ကားဈေး မသတ်မှတ်ရသေးပါ။ လက်လီဈေးဖြင့် တွက်ချက်ထားပါသည်။</p>}
                      </div>
                      <div className="flex items-center gap-1">
                        <Button type="button" size="icon" variant="outline" className="size-8" onClick={() => changeQty(l.key, -1)}><Minus className="size-3.5" /></Button>
                        <span className="w-8 text-center text-sm font-medium">{l.quantity}</span>
                        <Button type="button" size="icon" variant="outline" className="size-8" onClick={() => changeQty(l.key, 1)}><Plus className="size-3.5" /></Button>
                        <Button type="button" size="icon" variant="ghost" className="size-8 text-destructive" onClick={() => setCart((p) => p.filter((x) => x.key !== l.key))}><Trash2 className="size-3.5" /></Button>
                      </div>
                    </div>
                    {options.length > 1 && (
                      <SearchableSelect
                        compact
                        value={String(l.option.unit_id)}
                        onChange={(v) => changeUnit(l.key, Number(v))}
                        placeholder="ယူနစ်ရွေးပါ"
                        options={options.map((o) => ({
                          value: String(o.unit_id),
                          label: `${o.unit_name} · ${money(o.selling_price)}${o.conversion > 1 ? ` (=${o.conversion} ${l.product.unit?.name ?? ''})` : ''}`,
                        }))}
                      />
                    )}
                  </div>
                )
              })}
            </div>

            <div className="space-y-1 border-t pt-3 text-sm">
              <div className="flex justify-between"><span className="text-muted-foreground">စုစုပေါင်း</span><span>{money(subtotal)}</span></div>
              <div className="flex justify-between text-base font-semibold"><span>ပေးရငွေ</span><span>{money(grandTotal)}</span></div>
            </div>

            <Button type="button" className="w-full" disabled={cart.length === 0}
              onClick={() => { setErrors({}); setCheckoutOpen(true) }}>
              ငွေပေးချေမည်
            </Button>
          </CardContent>
        </Card>
      </div>

      <Dialog open={checkoutOpen} onOpenChange={(open) => {
        setCheckoutOpen(open)
        if (!open) { setErrors({}); focusSearch() }
      }}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>ငွေပေးချေမည်</DialogTitle>
            <DialogDescription>ပစ္စည်း {cart.length} မျိုး · စုစုပေါင်း {money(grandTotal)}</DialogDescription>
          </DialogHeader>
          <form className="space-y-4" onSubmit={(e) => void onSubmit(e)} noValidate>
            <div className="space-y-2">
              <Label>ဖောက်သည်</Label>
              <SearchableSelect autoFocus={!splitEnabled && method === 'credit'} allowCreate value={customerId} placeholder="လျှောက်လာဖောက်သည် သို့မဟုတ် အမည်ရိုက်ပါ"
                onChange={(v) => {
                  setErrors((p) => ({ ...p, payment: undefined }))
                  if (v.startsWith('new:')) {
                    void createCustomer(v.slice(4)).then((id) => setCustomerId(id ?? ''))
                  } else setCustomerId(v)
                }}
                options={[
                  { value: '', label: 'လျှောက်လာဖောက်သည်', match: '' },
                  ...customers.map((c) => ({
                    value: String(c.id),
                    label: `${c.name}${Number(c.outstanding_balance) > 0 ? ` (ကျန် ${money(c.outstanding_balance)})` : ''}`,
                    match: c.name,
                  })),
                ]} />
              {selectedCustomer && <p className="text-xs text-muted-foreground">Credit limit {money(selectedCustomer.credit_limit)} · လက်ရှိကျန်ငွေ {money(selectedCustomer.outstanding_balance)}</p>}
            </div>

            <div className="space-y-2"><Label>လျှော့ဈေး</Label><NumberInput min="0" value={discount} onValueChange={(v) => { setDiscount(v); setErrors((p) => ({ ...p, payment: undefined })) }} /></div>

            <div className="space-y-1 border-t pt-3 text-sm">
              <div className="flex justify-between"><span className="text-muted-foreground">စုစုပေါင်း</span><span>{money(subtotal)}</span></div>
              <div className="flex justify-between text-base font-semibold"><span>ပေးရငွေ</span><span>{money(grandTotal)}</span></div>
            </div>

            <div className="flex items-center justify-between">
              <Label>ငွေပေးချေနည်း</Label>
              <Button type="button" size="sm" variant={splitEnabled ? 'default' : 'outline'} onClick={() => { setSplitEnabled((v) => !v); setErrors({}) }}>
                {splitEnabled ? 'Single Payment' : 'Split Payment'}
              </Button>
            </div>

            {splitEnabled ? (
              <div className="space-y-2">
                {splitPayments.map((p, i) => (
                  <div key={i} className="grid grid-cols-[minmax(0,1fr)_minmax(0,7rem)_auto] items-end gap-2">
                    <div className="space-y-1">
                      {i === 0 && <Label className="text-xs">Method</Label>}
                      <SearchableSelect value={p.method} onChange={(v) => updateSplit(i, { method: v })} options={paymentMethods} />
                    </div>
                    <div className="space-y-1">
                      {i === 0 && <Label className="text-xs">Amount</Label>}
                      <NumberInput min="0" value={p.amount} aria-invalid={!!errors.paid}
                        onValueChange={(v) => updateSplit(i, { amount: v })} />
                    </div>
                    <Button type="button" size="icon" variant="ghost" className="size-10 text-destructive" disabled={splitPayments.length <= 1}
                      onClick={() => setSplitPayments((prev) => prev.filter((_, idx) => idx !== i))}><Trash2 className="size-3.5" /></Button>
                  </div>
                ))}
                <Button type="button" size="sm" variant="outline" onClick={() => setSplitPayments((prev) => [...prev, { method: 'card', amount: '' }])}>
                  <Plus className="mr-1 size-3.5" />Add payment
                </Button>
                {errors.paid && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
                <div className="flex justify-between text-sm"><span className="text-muted-foreground">ပေးငွေ စုစုပေါင်း</span><span>{money(splitPaidAmount)}</span></div>
                <div className="flex justify-between text-sm"><span className="text-muted-foreground">ကျန်ငွေ</span><span className={dueAmount > 0 ? 'font-medium text-destructive' : ''}>{money(dueAmount)}</span></div>
                <div className="flex justify-between text-sm"><span className="text-muted-foreground">ပြန်အမ်းငွေ</span><span>{money(changeAmount)}</span></div>
              </div>
            ) : (
              <div className="space-y-2">
                <div className="space-y-2">
                  <Label required>ပေးထားငွေ</Label>
                  <NumberInput autoFocus={method !== 'credit'} min="0" value={effectivePaid} disabled={method === 'credit'} aria-invalid={!!errors.paid}
                    onValueChange={(v) => { setPaid(v); setPaidTouched(true); setErrors((p) => ({ ...p, paid: false, payment: undefined })) }} />
                  {errors.paid && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
                </div>
                <div className="space-y-2">
                  <SearchableSelect value={method} onChange={(v) => { setMethod(v); setPaid(v === 'credit' ? '0' : ''); setPaidTouched(v === 'credit'); setErrors((p) => ({ ...p, payment: undefined })) }} options={[...paymentMethods, { value: 'credit', label: 'Credit' }]} />
                </div>
                <div className="flex justify-between text-sm"><span className="text-muted-foreground">ကျန်ငွေ</span><span className={dueAmount > 0 ? 'font-medium text-destructive' : ''}>{money(dueAmount)}</span></div>
                <div className="flex justify-between text-sm"><span className="text-muted-foreground">ပြန်အမ်းငွေ</span><span>{money(changeAmount)}</span></div>
              </div>
            )}
            <div className="space-y-2"><Label>မှတ်ချက်</Label><Input value={note} onChange={(e) => setNote(e.target.value)} /></div>
            {errors.payment && <p className="text-xs text-destructive">{errors.payment}</p>}
            {!errors.payment && overCreditLimit && <p className="text-xs text-destructive">အကြွေးကန့်သတ်ချက် ကျော်လွန်နေပါသည်</p>}
            <DialogFooter>
              <DialogClose asChild><Button type="button" variant="outline">မလုပ်တော့ပါ</Button></DialogClose>
              <Button type="submit" disabled={submitting}>{submitting ? 'သိမ်းနေသည်...' : 'ရောင်းချပြီး ဘောက်ချာထုတ်မည်'}</Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
      <BarcodeScannerDialog open={scanOpen} onOpenChange={setScanOpen} onDetected={(code) => { void onBarcodeScan(code) }} />
    </div>
  )
}
