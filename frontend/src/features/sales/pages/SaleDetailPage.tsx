import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { Link, useLocation, useNavigate, useParams } from 'react-router-dom'
import { Printer } from 'lucide-react'
import { toast } from 'sonner'
import { api } from '@/lib/api'
import { Button } from '@/components/ui/button'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { useKeyboardSettings } from '@/hooks/useKeyboardSettings'
import { isEditableElement, isEnterKey, matchesPrintShortcut } from '@/lib/keyboard-settings'
import { paymentMethodLabel, type Sale } from '../hooks/useSales'
import {
  DEFAULT_PRINTER_CONFIG,
  getPrinterConfig,
  isNativePrinting,
  printReceiptJob,
  printerErrorMessage,
  type PrinterConfig,
} from '@/lib/printer'
import {
  defaultReceiptLogoUrl,
  logoSizePercent,
  receiptDataFromSale,
  renderBarcodeDataUrl,
  renderQrDataUrl,
  renderReceiptPngBase64,
  shopLogoUrl,
  tenderedPaidAmount,
} from '@/lib/receipt'

const money = (n: string | number) => Number(n).toLocaleString() + ' ကျပ်'

type ReceiptSettings = {
  shop_name?: string | null
  phone?: string | null
  address?: string | null
  currency?: string | null
  receipt_footer?: string | null
  shop_logo?: string | null
  shop_logo_url?: string | null
}

export function SaleDetailPage() {
  const { id } = useParams()
  const location = useLocation()
  const navigate = useNavigate()
  const [keyboard] = useKeyboardSettings()
  const [sale, setSale] = useState<Sale | null>(null)
  const [shop, setShop] = useState<ReceiptSettings>({})
  const [printerCfg, setPrinterCfg] = useState<PrinterConfig>(DEFAULT_PRINTER_CONFIG)
  const [qrUrl, setQrUrl] = useState<string | null>(null)
  const [loadedKey, setLoadedKey] = useState('')
  const [printing, setPrinting] = useState(false)
  const autoReprintedRef = useRef(false)

  useEffect(() => {
    let active = true
    autoReprintedRef.current = false
    Promise.all([
      api.get(`/sales/${id}`).then((r) => r.data as Sale).catch(() => null),
      api.get('/settings/receipt').then((r) => (r.data.data || {}) as ReceiptSettings).catch(() => ({})),
    ]).then(([loadedSale, loadedShop]) => {
      if (!active) return
      setSale(loadedSale)
      setShop(loadedShop)
      setLoadedKey(String(id))
    })
    return () => { active = false }
  }, [id])

  useEffect(() => {
    const refresh = () => { void getPrinterConfig().then(setPrinterCfg).catch(() => undefined) }
    refresh()
    window.addEventListener('focus', refresh)
    window.addEventListener('beforeprint', refresh)
    return () => {
      window.removeEventListener('focus', refresh)
      window.removeEventListener('beforeprint', refresh)
    }
  }, [])

  const barcodeUrl = useMemo(
    () => (sale && printerCfg.showBarcode ? renderBarcodeDataUrl(sale.invoice_no, 420) : null),
    [sale, printerCfg.showBarcode],
  )

  useEffect(() => {
    if (!sale || !printerCfg.showQr) return
    let active = true
    void renderQrDataUrl(sale.invoice_no, 160).then((u) => { if (active) setQrUrl(u) })
    return () => { active = false }
  }, [sale, printerCfg.showQr])

  const onNativePrint = useCallback(async () => {
    if (!sale) return
    if (!isNativePrinting()) {
      window.print()
      return
    }
    setPrinting(true)
    try {
      const config = await getPrinterConfig()
      const receipt = receiptDataFromSale(sale, { ...shop, receipt_footer: config.receiptFooter || shop.receipt_footer })
      const rasterBase64 = await renderReceiptPngBase64(receipt, config)
      const result = await printReceiptJob({
        rasterBase64,
        cut: true,
        feedLines: 3,
        copies: config.copies,
        jobId: `sale-${sale.id}-${Date.now()}`,
      })
      if (result.ok) toast.success(result.message)
      else toast.error(result.message)
    } catch (err: unknown) {
      toast.error(printerErrorMessage(err))
    } finally {
      setPrinting(false)
    }
  }, [sale, shop])

  const printRef = useRef(onNativePrint)
  useEffect(() => { printRef.current = onNativePrint }, [onNativePrint])

  useEffect(() => {
    if (!keyboard.shortcutsEnabled) return
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return
      if (matchesPrintShortcut(event.key, keyboard)) {
        event.preventDefault()
        void printRef.current()
        return
      }
      if (isEnterKey(event.key) && !event.shiftKey && !isEditableElement(event.target)
        && !(event.target instanceof HTMLElement && event.target.closest('button, a, [role="button"]'))) {
        event.preventDefault()
        navigate('/pos')
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [keyboard, navigate])

  useEffect(() => {
    if (autoReprintedRef.current || !sale || loadedKey !== String(id)) return
    const state = location.state as { reprint?: boolean } | null
    if (!state?.reprint) return
    autoReprintedRef.current = true
    void printRef.current()
  }, [sale, loadedKey, id, location.state])

  if (!sale) return <div className="text-sm text-muted-foreground">ခဏစောင့်ပါ...</div>

  const salePayments = (sale.payments ?? []).filter((p) => p.type === 'sale')
  const voucherWidthMm = printerCfg.paperWidthMm || 80
  const logoBoxMm = ((voucherWidthMm - 6) * logoSizePercent(printerCfg.logoWidthPercent)) / 100
  const voucherStyle = {
    fontFamily: '"Pyidaungsu", ui-monospace, monospace',
    width: `${voucherWidthMm}mm`,
    maxWidth: `${voucherWidthMm}mm`,
    '--voucher-width': `${voucherWidthMm}mm`,
  } as React.CSSProperties
  const customerLabel = sale.customer?.name
    ? `${sale.customer.name}${sale.customer.phone ? ` (${sale.customer.phone})` : ''}`
    : (sale.customer?.phone || '')

  return (
    <div className="space-y-5">
      <div className="print:hidden space-y-5">
        <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ရောင်းအားများ', to: '/sales' }, { label: sale.invoice_no }]} />
        <PageHeader title="ဘောက်ချာ အသေးစိတ်" description={sale.invoice_no} action={<div className="flex gap-2"><Button variant="outline" onClick={() => window.print()}><Printer className="mr-1 size-4" />Browser Print</Button><Button onClick={() => void onNativePrint()} disabled={printing} title={keyboard.shortcutsEnabled ? `Shortcut: ${keyboard.printShortcut}` : undefined}><Printer className="mr-1 size-4" />{printing ? 'Printing...' : (isNativePrinting() ? 'Print Receipt' : 'Print')}{keyboard.shortcutsEnabled ? ` (${keyboard.printShortcut})` : ''}</Button></div>} />
      </div>

      <div className="flex justify-center">
        <div className="voucher bg-white p-[3mm] text-[11px] leading-snug text-black shadow-sm" style={voucherStyle}>
          {printerCfg.printLogo && (
            <div className="mb-2 flex justify-center">
              <img
                src={shopLogoUrl(shop) || defaultReceiptLogoUrl()}
                alt=""
                className="object-contain"
                style={{ maxWidth: `${logoBoxMm}mm`, maxHeight: `${logoBoxMm}mm` }}
                onError={(e) => {
                  const img = e.currentTarget
                  if (!img.dataset.fallback) {
                    img.dataset.fallback = '1'
                    img.src = defaultReceiptLogoUrl()
                  }
                }}
              />
            </div>
          )}

          {printerCfg.showStoreInfo && (
            <div className="text-center">
              <p className="text-sm font-bold">{shop.shop_name || 'Mini Mart'}</p>
              {shop.address && <p className="break-words">{shop.address}</p>}
              {shop.phone && <p>{shop.phone}</p>}
            </div>
          )}

          <div className="my-2 border-t border-dashed border-black" />

          <div className="space-y-0.5">
            <div className="flex justify-between gap-2"><span>ဘောက်ချာ</span><span className="font-medium">{sale.invoice_no}</span></div>
            <div className="flex justify-between gap-2"><span>အချိန်</span><span className="text-end">{new Date(sale.created_at).toLocaleString()}</span></div>
            {printerCfg.showCashier && <div className="flex justify-between gap-2"><span>ရောင်းသူ</span><span className="text-end">{sale.user?.name ?? '-'}</span></div>}
            {printerCfg.showCustomer && customerLabel && <div className="flex justify-between gap-2"><span>ဖောက်သည်</span><span className="text-end">{customerLabel}</span></div>}
          </div>

          <div className="my-2 border-t border-dashed border-black" />

          <table className="w-full table-fixed">
            <thead>
              <tr className="border-b border-dashed border-black text-start">
                <th className="pb-1 text-start font-semibold">ပစ္စည်း</th>
                <th className="w-10 pb-1 text-end font-semibold">အရေအတွက်</th>
                <th className="w-20 pb-1 text-end font-semibold">တန်ဖိုး</th>
              </tr>
            </thead>
            <tbody>
              {(sale.items || []).map((item) => (
                <tr key={item.id} className="align-top">
                  <td className="py-1 pe-1 break-words">
                    <div>{item.product?.name ?? 'ပစ္စည်း'}{item.unit?.name ? ` (${item.unit.name})` : ''}</div>
                    <div className="text-[10px]">{Number(item.unit_price).toLocaleString()} × {Number(item.quantity).toLocaleString()}</div>
                  </td>
                  <td className="py-1 text-end">{Number(item.quantity).toLocaleString()}</td>
                  <td className="py-1 text-end">{Number(item.line_total).toLocaleString()}</td>
                </tr>
              ))}
            </tbody>
          </table>

          <div className="my-2 border-t border-dashed border-black" />

          <div className="space-y-0.5">
            <div className="flex justify-between"><span>စုစုပေါင်း</span><span>{money(sale.subtotal)}</span></div>
            {Number(sale.discount_amount) > 0 && <div className="flex justify-between"><span>လျှော့ဈေး</span><span>-{money(sale.discount_amount)}</span></div>}
            <div className="flex justify-between border-t border-dashed border-black pt-1 text-xs font-bold"><span>ပေးရငွေ</span><span>{money(sale.grand_total)}</span></div>
            <div className="flex justify-between"><span>ပေးထားငွေ</span><span>{money(tenderedPaidAmount(sale))}</span></div>
            <div className="flex justify-between"><span>ကျန်ငွေ</span><span>{money(sale.due_amount)}</span></div>
            <div className="flex justify-between"><span>ပြန်အမ်းငွေ</span><span>{money(sale.change_amount)}</span></div>
          </div>

          <div className="my-2 border-t border-dashed border-black" />

          <div className="text-center text-[10px] space-y-1">
            {salePayments.length > 1 ? (
              <div className="space-y-0.5 text-start">
                <p>ငွေပေးချေနည်း</p>
                {salePayments.map((p) => (
                  <div key={p.id} className="flex justify-between"><span>{paymentMethodLabel(p.method)}</span><span>{money(p.amount)}</span></div>
                ))}
              </div>
            ) : (
              <p>ငွေပေးချေနည်း：{salePayments[0] ? paymentMethodLabel(salePayments[0].method) : 'Cash'}</p>
            )}
            {sale.note && <p className="break-words">မှတ်ချက်：{sale.note}</p>}
            {printerCfg.showBarcode && barcodeUrl && <img src={barcodeUrl} alt="" className="mx-auto block" />}
            {printerCfg.showQr && qrUrl && <img src={qrUrl} alt="" className="mx-auto block" />}
            {(printerCfg.receiptFooter || shop.receipt_footer) && <p className="break-words">{printerCfg.receiptFooter || shop.receipt_footer}</p>}
            <p>ဝယ်ယူအားပေးမှုအတွက် ကျေးဇူးတင်ပါသည်</p>
          </div>
        </div>
      </div>

      <div className="print:hidden flex flex-wrap items-center gap-3">
        <Button variant="outline" asChild><Link to="/sales">ရောင်းအားများသို့ ပြန်သွားမည်</Link></Button>
        {keyboard.shortcutsEnabled && <p className="text-xs text-muted-foreground">Enter → အသစ်ရောင်းချမည် · {keyboard.printShortcut} → ဘောက်ချာပုံနှိပ်မည်</p>}
      </div>
    </div>
  )
}
