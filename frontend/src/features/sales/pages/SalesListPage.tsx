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
import { combineVoucherPngBase64, renderBatchVoucherPngBase64, type RenderedBatchVoucher } from '@/lib/receipt'
import {
  batchSeparatorGapPx,
  buildBatchPrintHtml,
  loadBatchCheckpoint,
  localBusinessDate,
  nextCheckpointAfterRun,
  planBatchPrintGroups,
  saveBatchCheckpoint,
  selectBatchSalesToPrint,
  sortSalesChronologically,
  type BatchCheckpoint,
  type BatchRangeMode,
} from '../lib/batch-print'

const money = (n: string | number) => Number(n).toLocaleString() + ' ကျပ်'

export function SalesListPage() {
  const today = localBusinessDate()
  const { items, loading, search, setSearch, paymentStatus, setPaymentStatus, saleType, setSaleType, sort, dir, toggleSort, setPage, meta, load } = useSales()
  const onRowKeyDown = useTableRowKeyboard()
  const [target, setTarget] = useState<Sale | null>(null)
  const [batchOpen, setBatchOpen] = useState(false)
  const [batchSales, setBatchSales] = useState<Sale[]>([])
  const [batchLoading, setBatchLoading] = useState(false)
  const [printing, setPrinting] = useState(false)
  const [progress, setProgress] = useState({ done: 0, total: 0 })
  const [failedIds, setFailedIds] = useState<number[]>([])
  const [printRange, setPrintRange] = useState<BatchRangeMode>('continue')
  const [checkpoint, setCheckpoint] = useState<BatchCheckpoint | null>(() => loadBatchCheckpoint(today))

  const loadTodaySales = async () => {
    setBatchLoading(true)
    try {
      const { data } = await api.get('/sales', {
        params: { status: 'completed', date_from: today, date_to: today, all: 1, sort: 'created_at', dir: 'asc' },
      })
      setBatchSales(sortSalesChronologically(data.data || []))
    } catch (err: any) {
      toast.error(err.response?.data?.message || 'ရောင်းအားများ ရယူ၍မရပါ')
      setBatchSales([])
    } finally { setBatchLoading(false) }
  }

  const openBatch = async () => {
    setCheckpoint(loadBatchCheckpoint(today))
    await loadTodaySales()
    setBatchOpen(true)
  }

  useEffect(() => { void loadTodaySales() }, [])

  const continueSales = selectBatchSalesToPrint(batchSales, { mode: 'continue', today, checkpoint })
  const selectedSales = printRange === 'continue' ? continueSales : batchSales
  const selectedTotal = selectedSales.reduce((s, x) => s + Number(x.grand_total || 0), 0)
  const alreadyPrintedCount = batchSales.length - continueSales.length

  const printBatch = async (ids: number[]) => {
    setPrinting(true)
    setFailedIds([])
    try {
      const toPrint = sortSalesChronologically(ids.length ? batchSales.filter((s) => ids.includes(s.id)) : selectedSales)
      const config = await getPrinterConfig()
      const native = isNativePrinting()
      setProgress({ done: 0, total: toPrint.length })

      const vouchers: Array<{ id: number; image: RenderedBatchVoucher }> = []
      const failedSet = new Set<number>()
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
          const image = await renderBatchVoucherPngBase64({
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
          }, config.paperWidthMm)
          vouchers.push({ id: sale.id, image })
        } catch {
          failedSet.add(sale.id)
        }
        setProgress({ done: i + 1, total: toPrint.length })
      }

      if (!native) {
        if (vouchers.length > 0) {
          const iframe = document.createElement('iframe')
          iframe.style.position = 'absolute'
          iframe.style.top = '-10000px'
          iframe.style.left = '-10000px'
          iframe.style.width = `${config.paperWidthMm}mm`
          iframe.style.height = '800px'
          iframe.style.border = '0'
          document.body.appendChild(iframe)
          try {
            const doc = iframe.contentDocument || iframe.contentWindow?.document
            const win = iframe.contentWindow
            if (!doc || !win) throw new Error('Print frame unavailable')
            doc.open()
            doc.write(buildBatchPrintHtml(vouchers.map((v) => v.image.base64), config.paperWidthMm))
            doc.close()
            const imgs = Array.from(doc.images)
            const loaded = imgs.length === 0
              ? Promise.resolve()
              : Promise.all(imgs.map((i) => i.complete ? Promise.resolve() : new Promise<void>((res) => { i.onload = () => res(); i.onerror = () => res() })))
            await loaded
            win.focus()
            win.print()
          } catch {
            for (const v of vouchers) failedSet.add(v.id)
          } finally {
            document.body.removeChild(iframe)
          }
        }
      } else {
        const gapPx = batchSeparatorGapPx(config.paperWidthMm)
        const groups = planBatchPrintGroups(vouchers.map((v) => v.image.height), { gapPx })
        const runId = Date.now()

        for (let g = 0; g < groups.length; g++) {
          const groupItems = groups[g].map((idx) => vouchers[idx])
          const isLastGroup = g === groups.length - 1
          try {
            const combined = groupItems.length === 1
              ? groupItems[0].image
              : await combineVoucherPngBase64(groupItems.map((v) => v.image), config.paperWidthMm, gapPx)
            const result = await printReceiptJob({
              rasterBase64: combined.base64,
              cut: isLastGroup,
              feedLines: isLastGroup ? 3 : 0,
              copies: 1,
              jobId: `batch-${runId}-g${g}-${groupItems.map((v) => v.id).join('-')}`,
            })
            if (!result.ok) throw new Error(result.message || 'Print failed')
          } catch {
            for (const item of groupItems) failedSet.add(item.id)
          }
          setProgress({ done: toPrint.length, total: toPrint.length })
        }
      }

      const failed = toPrint.filter((s) => failedSet.has(s.id)).map((s) => s.id)
      const failCount = failed.length
      const okCount = toPrint.length - failCount

      const nextCp = nextCheckpointAfterRun(toPrint, failedSet, loadBatchCheckpoint(today) ?? checkpoint, today)
      if (nextCp && (!checkpoint || nextCp.saleId !== checkpoint.saleId || nextCp.createdAt !== checkpoint.createdAt || nextCp.date !== checkpoint.date)) {
        saveBatchCheckpoint(nextCp)
        setCheckpoint(nextCp)
      }

      setFailedIds(failed)
      toast.success(`Printed ${okCount} of ${toPrint.length}${failCount ? ` · ${failCount} failed` : ''}`)
      await loadTodaySales()
    } catch (err: any) {
      toast.error(err?.message || 'Printing failed')
    } finally {
      setPrinting(false)
    }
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
            <div className="space-y-2 rounded-md border p-3">
              <label className="flex items-start gap-2 cursor-pointer select-none">
                <input type="radio" name="batch-voucher-range" checked={printRange === 'continue'} onChange={() => setPrintRange('continue')} disabled={printing} className="mt-1 size-4 accent-primary" />
                <span>
                  <span className="block font-medium">Continue (new since last print)</span>
                  <span className="block text-xs text-muted-foreground">
                    {checkpoint
                      ? `Prints ${continueSales.length} new voucher(s) after ${checkpoint.invoiceNo || `sale #${checkpoint.saleId}`}`
                      : `No batch print yet today — prints all ${continueSales.length} voucher(s) so far`}
                  </span>
                </span>
              </label>
              <label className="flex items-start gap-2 cursor-pointer select-none">
                <input type="radio" name="batch-voucher-range" checked={printRange === 'all'} onChange={() => setPrintRange('all')} disabled={printing} className="mt-1 size-4 accent-primary" />
                <span>
                  <span className="block font-medium">From first of today (all)</span>
                  <span className="block text-xs text-muted-foreground">Reprints all {batchSales.length} completed voucher(s) from the start of today in order.</span>
                </span>
              </label>
            </div>
            <p>Vouchers to print: {selectedSales.length}</p>
            <p>Total: {money(selectedTotal)}</p>
            {printRange === 'all' && alreadyPrintedCount > 0 && (
              <p className="text-xs text-amber-600">Includes {alreadyPrintedCount} voucher(s) already printed earlier today.</p>
            )}
            {printRange === 'continue' && continueSales.length === 0 && (
              <p className="text-xs text-muted-foreground">
                {batchSales.length === 0 ? 'No completed vouchers found for today.' : 'No new vouchers since last print — choose \'From first of today\' to reprint all.'}
              </p>
            )}
            <p className="text-xs text-muted-foreground">Continuous print, 1 copy each — paper feeds and cuts once at the end.</p>
            <p>Printer: {printing ? 'Printing...' : 'Configured printer'}</p>
            {printing && <p>Printing {progress.done} of {progress.total}</p>}
            {failedIds.length > 0 && <p className="text-destructive">Failed: {failedIds.length}</p>}
          </div>
          <DialogFooter>
            <Button variant="outline" onClick={() => setBatchOpen(false)} disabled={printing}>Cancel</Button>
            {failedIds.length > 0 ? (
              <Button onClick={() => void printBatch(failedIds)} disabled={printing || batchLoading}>Retry Failed</Button>
            ) : (
              <Button onClick={() => void printBatch([])} disabled={printing || batchLoading || selectedSales.length === 0}>Print</Button>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}
