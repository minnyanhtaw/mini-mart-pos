import { useEffect, useState } from 'react'
import { Link } from 'react-router-dom'
import { toast } from 'sonner'
import { Eye, Plus, Printer, Trash2 } from 'lucide-react'
import { api } from '@/lib/api'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { ListToolbar } from '@/components/common/ListToolbar'
import { PaginationBar } from '@/components/common/PaginationBar'
import { ConfirmDialog } from '@/components/common/ConfirmDialog'
import { SortableHead } from '@/components/common/SortableHead'
import { SearchableSelect } from '@/components/ui/searchable-select'
import { useSales, paymentStatusLabel, type Sale } from '../hooks/useSales'
import { useTableRowKeyboard } from '@/hooks/useTableRowKeyboard'
import { getPrinterConfig, isNativePrinting, printReceiptJob } from '@/lib/printer'
import { renderBatchVoucherPngBase64 } from '@/lib/receipt'

const money = (n: string | number) => Number(n).toLocaleString() + ' ကျပ်'

export function SalesListPage() {
  const { items, loading, search, setSearch, paymentStatus, setPaymentStatus, saleType, setSaleType, sort, dir, toggleSort, setPage, meta, load } = useSales()
  const onRowKeyDown = useTableRowKeyboard()
  const [target, setTarget] = useState<Sale | null>(null)
  const [batchOpen, setBatchOpen] = useState(false)
  const [batchSales, setBatchSales] = useState<Sale[]>([])
  const [batchLoading, setBatchLoading] = useState(false)
  const [printing, setPrinting] = useState(false)
  const [progress, setProgress] = useState({ done: 0, total: 0 })
  const [failedIds, setFailedIds] = useState<number[]>([])

  const today = new Date().toISOString().slice(0, 10)

  const loadTodaySales = async () => {
    setBatchLoading(true)
    try {
      const { data } = await api.get('/sales', {
        params: { status: 'completed', date_from: today, date_to: today, all: 1 },
      })
      setBatchSales(data.data || [])
    } catch (err: any) {
      toast.error(err.response?.data?.message || 'ရောင်းအားများ ရယူ၍မရပါ')
      setBatchSales([])
    } finally { setBatchLoading(false) }
  }

  const openBatch = async () => {
    await loadTodaySales()
    setBatchOpen(true)
  }

  useEffect(() => { void loadTodaySales() }, [])

  const batchTotal = batchSales.reduce((s, x) => s + Number(x.grand_total || 0), 0)

  const printBatch = async (ids: number[]) => {
    setPrinting(true)
    setFailedIds([])
    const toPrint = ids.length ? batchSales.filter((s) => ids.includes(s.id)) : batchSales
    const config = await getPrinterConfig()
    let okCount = 0
    let failCount = 0
    const failed: number[] = []
    setProgress({ done: 0, total: toPrint.length })
    const webImages: string[] = []
    for (let i = 0; i < toPrint.length; i++) {
      const sale = toPrint[i]
      try {
        const { data } = await api.get(`/sales/${sale.id}`)
        const items = (data.items ?? []).map((item: any) => ({
          name: item.product?.name ?? 'ပစ္စည်း',
          quantity: item.quantity ?? 0,
          unitPrice: item.unit_price ?? 0,
          lineTotal: item.line_total ?? 0,
        }))
        const voucher: { invoiceNo: string; createdAt: string; cashierName?: string | null; customerName?: string | null; items: typeof items; discountAmount?: number | string; grandTotal: number | string; payments: Array<{ method: string; amount: number | string }>; changeAmount?: number | string; dueAmount?: number | string } = {
          invoiceNo: data.invoice_no ?? String(sale.id),
          createdAt: data.created_at ?? new Date().toISOString(),
          cashierName: data.user?.name ?? null,
          customerName: data.customer?.name ?? null,
          items,
          discountAmount: data.discount_amount ?? 0,
          grandTotal: data.grand_total ?? 0,
          payments: (data.payments ?? []).map((p: any) => ({ method: p.method ?? 'cash', amount: p.amount ?? 0 })),
          changeAmount: data.change_amount ?? 0,
          dueAmount: data.due_amount ?? 0,
        }
        const rasterBase64 = await renderBatchVoucherPngBase64(voucher)
        if (!isNativePrinting()) {
          webImages.push(rasterBase64)
          okCount++
        } else {
          const result = await printReceiptJob({ rasterBase64, cut: true, feedLines: 3, copies: config.copies, jobId: `sale-${sale.id}` })
          if (result.ok) okCount++
          else { failCount++; failed.push(sale.id) }
        }
      } catch (e) {
        failCount++
        failed.push(sale.id)
      }
      setProgress({ done: i + 1, total: toPrint.length })
    }
    if (!isNativePrinting() && webImages.length > 0) {
      const iframe = document.createElement('iframe')
      iframe.style.position = 'absolute'
      iframe.style.top = '-10000px'
      iframe.style.left = '-10000px'
      iframe.style.width = '600px'
      iframe.style.height = '800px'
      iframe.style.border = '0'
      document.body.appendChild(iframe)
      try {
        const doc = iframe.contentDocument || iframe.contentWindow?.document
        if (doc) {
          doc.write('<html><head><title>Print Vouchers</title><style>@media print{body{margin:0}}body{font-family:sans-serif}img{display:block;width:100%;max-width:600px;margin:0 auto;page-break-after:always}img:last-child{page-break-after:auto}</style></head><body>')
          for (const img of webImages) doc.write(`<img src="data:image/png;base64,${img}" />`)
          doc.write('</body></html>')
          doc.close()
          const win = iframe.contentWindow
          if (win) {
            const imgs = Array.from(doc.images)
            const loaded = imgs.length === 0
              ? Promise.resolve()
              : Promise.all(imgs.map((i) => i.complete ? Promise.resolve() : new Promise<void>((res) => { i.onload = () => res(); i.onerror = () => res() })))
            await loaded
            win.focus()
            win.print()
            okCount = webImages.length
          } else {
            failCount += webImages.length
            okCount = 0
          }
        } else {
          failCount += webImages.length
          okCount = 0
        }
      } catch (e) {
        failCount += webImages.length
        okCount = 0
      } finally {
        document.body.removeChild(iframe)
      }
    }
    setFailedIds(failed)
    toast.success(`Printed ${okCount} of ${toPrint.length}${failCount ? ` · ${failCount} failed` : ''}`)
    setPrinting(false)
  }

  const onDelete = async () => {
    if (!target) return
    try { await api.delete(`/sales/${target.id}`); toast.success('ရောင်းအား ပြန်ဖျက်ပြီးပါပြီ'); setTarget(null); void load() }
    catch (err: any) { toast.error(err.response?.data?.message || 'ဖျက်၍မရပါ') }
  }

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ရောင်းအားများ' }]} />
      <PageHeader title="ရောင်းအားများ" description="ဘောက်ချာနှင့် ငွေပေးချေမှု မှတ်တမ်းများ" action={
    <div className="flex gap-2">
      <Button variant="outline" onClick={openBatch} disabled={batchLoading}>
        <Printer className="mr-1 size-4" />Print Today's Vouchers {batchSales.length ? `(${batchSales.length})` : ''}
      </Button>
      <Button asChild><Link to="/pos"><Plus className="mr-1 size-4" />ရောင်းချမည်</Link></Button>
    </div>
  } />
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
              <tbody onKeyDown={onRowKeyDown}>
                {loading && <tr><td className="py-8 text-center text-muted-foreground" colSpan={7}>ခဏစောင့်ပါ...</td></tr>}
                {!loading && items.map((s) => (
                  <tr key={s.id} tabIndex={0} data-row-index data-row-href={`/sales/${s.id}`} className="border-b last:border-0 outline-none transition-colors hover:bg-muted/50 focus-visible:ring-2 focus-visible:ring-ring">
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

      <Dialog open={batchOpen} onOpenChange={(o) => { if (!printing) setBatchOpen(o) }}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Print Today's Vouchers</DialogTitle>
            <DialogDescription>Business date: {today}</DialogDescription>
          </DialogHeader>
          <div className="space-y-2 text-sm">
            <p>Vouchers: {batchSales.length}</p>
            <p>Total: {money(batchTotal)}</p>
            <p>Printer: {printing ? 'Printing...' : 'Configured printer'}</p>
            {printing && <p>Printing {progress.done} of {progress.total}</p>}
            {failedIds.length > 0 && <p className="text-destructive">Failed: {failedIds.length}</p>}
          </div>
          <DialogFooter>
            <Button variant="outline" onClick={() => setBatchOpen(false)} disabled={printing}>Cancel</Button>
            {failedIds.length > 0 ? (
              <Button onClick={() => void printBatch(failedIds)} disabled={printing}>Retry Failed</Button>
            ) : (
              <Button onClick={() => void printBatch([])} disabled={printing || batchSales.length === 0}>Print</Button>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}
