import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { toast } from 'sonner'
import { Minus, Plus, ScanLine, Trash2 } from 'lucide-react'
import { api } from '@/lib/api'
import { useDebounce } from '@/hooks/useDebounce'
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
import type { Customer } from '@/features/customers/hooks/useCustomers'

type UnitOption = { unit_id: number; unit_name: string; selling_price: number; conversion: number }
type CartLine = { key: string; product: Product; option: UnitOption; quantity: number }

const money = (n: number | string) => Number(n).toLocaleString() + ' ကျပ်'

const unitOptions = (p: Product): UnitOption[] => {
  const base: UnitOption = {
    unit_id: Number(p.unit_id ?? p.unit?.id ?? 0),
    unit_name: p.unit?.name ?? '',
    selling_price: Number(p.selling_price),
    conversion: 1,
  }
  const extras = (p.product_units ?? [])
    .filter((u) => Number(u.unit_id) !== base.unit_id)
    .map((u) => ({
      unit_id: Number(u.unit_id),
      unit_name: u.unit?.name ?? '',
      selling_price: Number(u.selling_price ?? p.selling_price),
      conversion: conversionForUnit(p, u.unit_id),
    }))
  return [base, ...extras]
}

const availableQty = (p: Product, option: UnitOption) => Math.max(0, Math.floor(Number(p.stock) / option.conversion))

export function PosPage() {
  const navigate = useNavigate()
  const searchRef = useRef<HTMLInputElement>(null)
  const [search, setSearch] = useState('')
  const debounced = useDebounce(search, 300)
  const [products, setProducts] = useState<Product[]>([])
  const [loadingProducts, setLoadingProducts] = useState(false)
  const [customers, setCustomers] = useState<Customer[]>([])
  const [cart, setCart] = useState<CartLine[]>([])
  const [checkoutOpen, setCheckoutOpen] = useState(false)
  const [customerId, setCustomerId] = useState('')
  const [discount, setDiscount] = useState('0')
  const [tax, setTax] = useState('0')
  const [paid, setPaid] = useState('')
  const [paidTouched, setPaidTouched] = useState(false)
  const [method, setMethod] = useState('cash')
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

  const addToCart = (product: Product, option?: UnitOption) => {
    setErrors((p) => ({ ...p, payment: undefined }))
    const chosen = option ?? unitOptions(product)[0]
    const key = `${product.id}:${chosen.unit_id}`
    setCart((prev) => {
      const existing = prev.find((l) => l.key === key)
      const current = existing?.quantity ?? 0
      if (current >= availableQty(product, chosen)) {
        toast.error(`လက်ကျန်မလုံလောက်ပါ: ${product.name}`)
        return prev
      }
      if (existing) return prev.map((l) => l.key === key ? { ...l, quantity: l.quantity + 1 } : l)
      return [...prev, { key, product, option: chosen, quantity: 1 }]
    })
    focusSearch()
  }

  const changeQty = (key: string, delta: number) => {
    setCart((prev) => prev.flatMap((l) => {
      if (l.key !== key) return [l]
      const next = l.quantity + delta
      if (next <= 0) return []
      if (next > availableQty(l.product, l.option)) {
        toast.error(`လက်ကျန်မလုံလောက်ပါ: ${l.product.name}`)
        return [l]
      }
      return [{ ...l, quantity: next }]
    }))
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

  const subtotal = useMemo(() => cart.reduce((sum, l) => sum + l.option.selling_price * l.quantity, 0), [cart])
  const discountAmount = Math.max(0, Number(discount || 0))
  const taxAmount = Math.max(0, Number(tax || 0))
  const grandTotal = Math.max(0, subtotal - Math.min(discountAmount, subtotal) + taxAmount)
  const effectivePaid = method === 'credit' ? '0' : (paidTouched ? paid : String(grandTotal))
  const paidAmount = Math.max(0, Number(effectivePaid || 0))
  const dueAmount = Math.max(0, grandTotal - paidAmount)
  const changeAmount = Math.max(0, paidAmount - grandTotal)
  const selectedCustomer = customers.find((c) => String(c.id) === customerId)
  const overCreditLimit = !!selectedCustomer
    && Number(selectedCustomer.credit_limit) > 0
    && Number(selectedCustomer.outstanding_balance) + dueAmount > Number(selectedCustomer.credit_limit)

  const onSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    const next: typeof errors = { paid: !String(effectivePaid).trim() }
    if (discountAmount > subtotal) next.payment = 'လျှော့ဈေး စုစုပေါင်းထက် ပိုနေပါသည်'
    else if (method === 'credit' && !customerId) next.payment = 'အကြွေးရောင်းရန် ဖောက်သည် ရွေးချယ်ပါ'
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
      const { data } = await api.post('/sales', {
        customer_id: customerId ? Number(customerId) : null,
        payment_method: method,
        discount_amount: discountAmount,
        tax_amount: taxAmount,
        paid_amount: paidAmount,
        note: note.trim() || null,
        items: cart.map((l) => ({
          product_id: l.product.id,
          unit_id: l.option.unit_id,
          quantity: l.quantity,
          unit_price: l.option.selling_price,
        })),
      })
      toast.success(`ရောင်းချပြီးပါပြီ · ${data.invoice_no}`)
      setCart([])
      setCustomerId('')
      setDiscount('0')
      setTax('0')
      setPaid('')
      setPaidTouched(false)
      setMethod('cash')
      setNote('')
      setErrors({})
      setCheckoutOpen(false)
      navigate(`/sales/${data.id}`)
    } catch (err: any) {
      const message = err.response?.data?.errors?.items?.[0]
        || err.response?.data?.errors?.discount_amount?.[0]
        || err.response?.data?.errors?.customer_id?.[0]
        || err.response?.data?.message
        || 'ရောင်းချ၍မရပါ'
      toast.error(message)
    } finally { setSubmitting(false) }
  }

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ရောင်းချမည်' }]} />
      <PageHeader title="ရောင်းချမည်" description="ပစ္စည်းရွေးချယ်၍ ချက်ချင်း ဘောက်ချာထုတ်ပါ" />

      <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_24rem]">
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
            </div>
            {loadingProducts && <p className="text-sm text-muted-foreground">ခဏစောင့်ပါ...</p>}
            <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
              {!loadingProducts && products.map((p) => {
                const options = unitOptions(p)
                const base = options[0]
                const extras = options.slice(1)
                const inCart = cart.find((l) => l.key === `${p.id}:${base.unit_id}`)?.quantity ?? 0
                const usedBase = cart.filter((l) => l.product.id === p.id).reduce((sum, l) => sum + l.quantity * l.option.conversion, 0)
                const remainingBase = Math.max(0, Number(p.stock) - usedBase)
                const soldOut = availableQty(p, base) <= inCart
                return (
                  <div key={p.id} className="rounded-lg border bg-background p-3">
                    <button type="button" disabled={soldOut} onClick={() => addToCart(p, base)}
                      className="flex w-full items-center gap-3 text-start disabled:cursor-not-allowed disabled:opacity-50">
                      {p.image_url ? <img src={p.image_url} alt={p.name} className="size-12 shrink-0 rounded-md border object-cover" /> : <div className="flex size-12 shrink-0 items-center justify-center rounded-md bg-muted text-xs text-muted-foreground">ပုံ</div>}
                      <div className="min-w-0 flex-1">
                        <p className="truncate text-sm font-medium">{p.name}</p>
                        <p className="text-sm font-semibold text-primary">{money(base.selling_price)}{base.unit_name ? <span className="text-xs font-normal text-muted-foreground"> / {base.unit_name}</span> : null}</p>
                        <p className="text-xs text-muted-foreground">လက်ကျန် {stockBreakdown(p, remainingBase)}</p>
                      </div>
                    </button>
                    {extras.length > 0 && (
                      <div className="mt-2 flex flex-wrap gap-1.5 border-t pt-2">
                        {extras.map((opt) => {
                          const used = cart.find((l) => l.key === `${p.id}:${opt.unit_id}`)?.quantity ?? 0
                          const available = availableQty(p, opt)
                          return (
                            <button key={opt.unit_id} type="button" disabled={used >= available}
                              onClick={() => addToCart(p, opt)}
                              className="rounded-md border bg-muted/40 px-2 py-1 text-xs transition-colors hover:border-primary hover:bg-primary/5 disabled:cursor-not-allowed disabled:opacity-50">
                              {opt.unit_name} · {money(opt.selling_price)} <span className="text-muted-foreground">({available - used})</span>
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
          <CardHeader className="pb-3"><CardTitle>ရောင်းချစာရင်း</CardTitle></CardHeader>
          <CardContent className="space-y-4">
            <div className="max-h-72 space-y-2 overflow-y-auto">
              {cart.length === 0 && <p className="py-6 text-center text-sm text-muted-foreground">ပစ္စည်း မရွေးချယ်ရသေးပါ</p>}
              {cart.map((l) => (
                <div key={l.key} className="flex items-center gap-2 rounded-md border p-2">
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-sm font-medium">{l.product.name}</p>
                    <p className="text-xs text-muted-foreground">{money(l.option.selling_price)}{l.option.unit_name ? ` / ${l.option.unit_name}` : ''}{l.option.conversion > 1 ? ` (=${l.option.conversion} ${l.product.unit?.name ?? ''})` : ''}</p>
                  </div>
                  <div className="flex items-center gap-1">
                    <Button type="button" size="icon" variant="outline" className="size-8" onClick={() => changeQty(l.key, -1)}><Minus className="size-3.5" /></Button>
                    <span className="w-8 text-center text-sm font-medium">{l.quantity}</span>
                    <Button type="button" size="icon" variant="outline" className="size-8" onClick={() => changeQty(l.key, 1)}><Plus className="size-3.5" /></Button>
                    <Button type="button" size="icon" variant="ghost" className="size-8 text-destructive" onClick={() => setCart((p) => p.filter((x) => x.key !== l.key))}><Trash2 className="size-3.5" /></Button>
                  </div>
                </div>
              ))}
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
              <SearchableSelect autoFocus={method === 'credit'} allowCreate value={customerId} placeholder="လျှောက်လာဖောက်သည် သို့မဟုတ် အမည်ရိုက်ပါ"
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
              {selectedCustomer && <p className="text-xs text-muted-foreground">ခရက်ဒစ်ကန်သတ်း {money(selectedCustomer.credit_limit)} · လက်ရှိကျန်ငွေ {money(selectedCustomer.outstanding_balance)}</p>}
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div className="space-y-2"><Label>လျှော့ဈေး</Label><NumberInput min="0" value={discount} onValueChange={(v) => { setDiscount(v); setErrors((p) => ({ ...p, payment: undefined })) }} /></div>
              <div className="space-y-2"><Label>အခွန်</Label><NumberInput min="0" value={tax} onValueChange={setTax} /></div>
            </div>

            <div className="space-y-1 border-t pt-3 text-sm">
              <div className="flex justify-between"><span className="text-muted-foreground">စုစုပေါင်း</span><span>{money(subtotal)}</span></div>
              <div className="flex justify-between text-base font-semibold"><span>ပေးရငွေ</span><span>{money(grandTotal)}</span></div>
            </div>

            <div className="space-y-2">
              <Label required>ပေးထားငွေ</Label>
              <NumberInput autoFocus={method !== 'credit'} min="0" value={effectivePaid} disabled={method === 'credit'} aria-invalid={!!errors.paid}
                onValueChange={(v) => { setPaid(v); setPaidTouched(true); setErrors((p) => ({ ...p, paid: false, payment: undefined })) }} />
              {errors.paid && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
              <div className="flex justify-between text-sm"><span className="text-muted-foreground">ကျန်ငွေ</span><span className={dueAmount > 0 ? 'font-medium text-destructive' : ''}>{money(dueAmount)}</span></div>
              <div className="flex justify-between text-sm"><span className="text-muted-foreground">ပြန်ငွေ</span><span>{money(changeAmount)}</span></div>
            </div>

            <div className="space-y-2">
              <Label>ငွေပေးချေနည်း</Label>
              <SearchableSelect value={method} onChange={(v) => { setMethod(v); setPaid(v === 'credit' ? '0' : ''); setPaidTouched(v === 'credit'); setErrors((p) => ({ ...p, payment: undefined })) }} options={[{ value: 'cash', label: 'ငွေသား' }, { value: 'card', label: 'ကတ်' }, { value: 'transfer', label: 'လွှဲပြောင်း' }, { value: 'credit', label: 'အကြွေး' }]} />
            </div>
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
    </div>
  )
}
