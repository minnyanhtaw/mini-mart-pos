import type { PrinterConfig } from './printer'

export type ReceiptLineItem = {
  name: string
  unitName?: string | null
  quantity: number | string
  unitPrice: number | string
  lineTotal: number | string
}

export type ReceiptPayment = {
  method: string
  amount: number | string
}

export type ReceiptData = {
  shopName?: string | null
  shopAddress?: string | null
  shopPhone?: string | null
  receiptFooter?: string | null
  invoiceNo: string
  createdAt: string
  cashierName?: string | null
  customerName?: string | null
  customerPhone?: string | null
  items: ReceiptLineItem[]
  subtotal: number | string
  discountAmount: number | string
  grandTotal: number | string
  paidAmount: number | string
  dueAmount: number | string
  changeAmount: number | string
  payments: ReceiptPayment[]
  note?: string | null
  saleId?: number | string
}

const money = (n: number | string) => Number(n || 0).toLocaleString()

export function buildReceiptTextLines(data: ReceiptData, config: PrinterConfig): string[] {
  const lines: string[] = []
  const center = (s: string) => s
  if (config.showStoreInfo) {
    if (data.shopName) lines.push(center(data.shopName))
    if (data.shopAddress) lines.push(data.shopAddress)
    if (data.shopPhone) lines.push(data.shopPhone)
  }
  lines.push('--------------------------------')
  lines.push(`Invoice: ${data.invoiceNo}`)
  lines.push(`Date: ${new Date(data.createdAt).toLocaleString()}`)
  if (config.showCashier && data.cashierName) lines.push(`Cashier: ${data.cashierName}`)
  if (config.showCustomer && (data.customerName || data.customerPhone)) {
    lines.push(`Customer: ${data.customerName || ''}${data.customerPhone ? ` (${data.customerPhone})` : ''}`.trim())
  }
  lines.push('--------------------------------')
  for (const item of data.items) {
    lines.push(`${item.name}${item.unitName ? ` (${item.unitName})` : ''}`)
    lines.push(`  ${money(item.quantity)} x ${money(item.unitPrice)} = ${money(item.lineTotal)}`)
  }
  lines.push('--------------------------------')
  lines.push(`Subtotal: ${money(data.subtotal)}`)
  if (Number(data.discountAmount) > 0) lines.push(`Discount: -${money(data.discountAmount)}`)
  lines.push(`TOTAL: ${money(data.grandTotal)}`)
  lines.push(`Paid: ${money(data.paidAmount)}`)
  lines.push(`Due: ${money(data.dueAmount)}`)
  lines.push(`Change: ${money(data.changeAmount)}`)
  lines.push('--------------------------------')
  if (data.payments.length > 1) {
    lines.push('Payments:')
    for (const p of data.payments) lines.push(`  ${p.method}: ${money(p.amount)}`)
  } else if (data.payments[0]) {
    lines.push(`Payment: ${data.payments[0].method}`)
  }
  if (data.note) lines.push(`Note: ${data.note}`)
  const footer = (config.receiptFooter || data.receiptFooter || '').trim()
  if (footer) lines.push(footer)
  lines.push('Thank you')
  return lines
}

function wrapText(ctx: CanvasRenderingContext2D, text: string, maxWidth: number): string[] {
  const raw = String(text ?? '')
  if (!raw) return ['']
  // Prefer word wrapping but fall back to character wrapping for Burmese/no-space text.
  const words = raw.split(/\s+/).filter(Boolean)
  const lines: string[] = []
  let line = ''
  const pushLine = () => { if (line) { lines.push(line); line = '' } }
  const fits = (s: string) => ctx.measureText(s).width <= maxWidth

  if (words.length <= 1) {
    // character wrap
    let current = ''
    for (const ch of Array.from(raw)) {
      const next = current + ch
      if (current && !fits(next)) { lines.push(current); current = ch } else { current = next }
    }
    if (current) lines.push(current)
    return lines.length ? lines : ['']
  }

  for (const word of words) {
    const next = line ? `${line} ${word}` : word
    if (fits(next)) {
      line = next
      continue
    }
    if (line) pushLine()
    if (fits(word)) {
      line = word
    } else {
      // break long word by char
      let current = ''
      for (const ch of Array.from(word)) {
        const n2 = current + ch
        if (current && !fits(n2)) { lines.push(current); current = ch } else { current = n2 }
      }
      line = current
    }
  }
  pushLine()
  return lines.length ? lines : ['']
}

export async function renderReceiptPngBase64(data: ReceiptData, config: PrinterConfig): Promise<string> {
  // Ensure font is ready (Pyidaungsu is bundled in app CSS/fonts; browser will fallback if not loaded)
  if (document.fonts?.ready) {
    try { await document.fonts.ready } catch { /* ignore */ }
  }

  const width = config.paperWidthMm === 58 ? 384 : 576
  const margin = config.paperWidthMm === 58 ? 12 : 20
  const contentWidth = width - margin * 2
  const lineHeight = 28
  const smallLineHeight = 24
  const fontFamily = '"Pyidaungsu", "Noto Sans Myanmar", "Myanmar Text", system-ui, sans-serif'
  const regular = `400 24px ${fontFamily}`
  const bold = `700 26px ${fontFamily}`
  const small = `400 20px ${fontFamily}`
  const smallBold = `700 20px ${fontFamily}`

  // Measure pass
  const measureCanvas = document.createElement('canvas')
  measureCanvas.width = width
  measureCanvas.height = 100
  const m = measureCanvas.getContext('2d')
  if (!m) throw new Error('Canvas not supported')

  // Structured rows for easier drawing
  type Row =
    | { kind: 'text'; text: string; font: string; align: 'left' | 'center' | 'right'; lh: number }
    | { kind: 'pair'; left: string; right: string; font: string; lh: number }
    | { kind: 'hr'; lh: number }
    | { kind: 'gap'; lh: number }
  const rows: Row[] = []
  const pushWrapped = (text: string, font: string, align: 'left' | 'center' | 'right', lh: number, maxWidth = contentWidth) => {
    m.font = font
    for (const line of wrapText(m, text, maxWidth)) rows.push({ kind: 'text', text: line, font, align, lh })
  }
  const pushPair = (left: string, right: string, font = regular, lh = lineHeight) => {
    m.font = font
    const rightW = m.measureText(right).width
    const leftMax = Math.max(40, contentWidth - rightW - 12)
    const leftLines = wrapText(m, left, leftMax)
    rows.push({ kind: 'pair', left: leftLines[0] || '', right, font, lh })
    for (let i = 1; i < leftLines.length; i++) rows.push({ kind: 'text', text: leftLines[i], font, align: 'left', lh })
  }
  const hr = () => rows.push({ kind: 'hr', lh: 18 })
  const gap = (px = 8) => rows.push({ kind: 'gap', lh: px })

  if (config.showStoreInfo) {
    if (data.shopName) pushWrapped(data.shopName, bold, 'center', 34)
    if (data.shopAddress) pushWrapped(data.shopAddress, small, 'center', smallLineHeight)
    if (data.shopPhone) pushWrapped(data.shopPhone, small, 'center', smallLineHeight)
  }
  hr()
  pushPair('ဘောက်ချာ', data.invoiceNo, regular)
  pushPair('အချိန်', new Date(data.createdAt).toLocaleString(), small, smallLineHeight)
  if (config.showCashier && data.cashierName) pushPair('ရောင်းသူ', data.cashierName, small, smallLineHeight)
  if (config.showCustomer && (data.customerName || data.customerPhone)) {
    const c = `${data.customerName || ''}${data.customerPhone ? ` (${data.customerPhone})` : ''}`.trim()
    if (c) pushPair('ဖောက်သည်', c, small, smallLineHeight)
  }
  hr()
  pushWrapped('ပစ္စည်း', smallBold, 'left', smallLineHeight)
  for (const item of data.items) {
    pushWrapped(`${item.name}${item.unitName ? ` (${item.unitName})` : ''}`, regular, 'left', lineHeight)
    pushPair(`  ${money(item.quantity)} x ${money(item.unitPrice)}`, money(item.lineTotal), small, smallLineHeight)
  }
  hr()
  pushPair('စုစုပေါင်း', money(data.subtotal), regular)
  if (Number(data.discountAmount) > 0) pushPair('လျှော့ဈေး', `-${money(data.discountAmount)}`, regular)
  pushPair('ပေးရငွေ', money(data.grandTotal), bold, 32)
  pushPair('ပေးထားငွေ', money(data.paidAmount), regular)
  pushPair('ကျန်ငွေ', money(data.dueAmount), regular)
  pushPair('ပြန်အမ်းငွေ', money(data.changeAmount), regular)
  hr()
  if (data.payments.length > 1) {
    pushWrapped('ငွေပေးချေနည်း', smallBold, 'left', smallLineHeight)
    for (const p of data.payments) pushPair(`  ${p.method}`, money(p.amount), small, smallLineHeight)
  } else if (data.payments[0]) {
    pushPair('ငွေပေးချေနည်း', data.payments[0].method, small, smallLineHeight)
  }
  if (data.note) { gap(4); pushWrapped(`မှတ်ချက်: ${data.note}`, small, 'left', smallLineHeight) }
  const footer = (config.receiptFooter || data.receiptFooter || '').trim()
  if (footer) { gap(4); pushWrapped(footer, small, 'center', smallLineHeight) }
  gap(6)
  pushWrapped('ကျေးဇူးတင်ပါသည်', smallBold, 'center', smallLineHeight)
  gap(16)

  const totalHeight = rows.reduce((sum, r) => sum + r.lh, 0) + margin * 2
  const canvas = document.createElement('canvas')
  canvas.width = width
  canvas.height = Math.max(100, Math.ceil(totalHeight))
  const ctx = canvas.getContext('2d')
  if (!ctx) throw new Error('Canvas not supported')
  ctx.fillStyle = '#ffffff'
  ctx.fillRect(0, 0, canvas.width, canvas.height)
  ctx.fillStyle = '#000000'
  ctx.textBaseline = 'top'

  let y = margin
  for (const row of rows) {
    if (row.kind === 'gap') { y += row.lh; continue }
    if (row.kind === 'hr') {
      const yy = y + Math.floor(row.lh / 2)
      ctx.strokeStyle = '#000'
      ctx.lineWidth = 2
      ctx.setLineDash([6, 4])
      ctx.beginPath()
      ctx.moveTo(margin, yy)
      ctx.lineTo(width - margin, yy)
      ctx.stroke()
      ctx.setLineDash([])
      y += row.lh
      continue
    }
    ctx.font = row.font
    ctx.fillStyle = '#000'
    if (row.kind === 'pair') {
      ctx.textAlign = 'left'
      ctx.fillText(row.left, margin, y)
      ctx.textAlign = 'right'
      ctx.fillText(row.right, width - margin, y)
      ctx.textAlign = 'left'
      y += row.lh
      continue
    }
    if (row.align === 'center') {
      ctx.textAlign = 'center'
      ctx.fillText(row.text, width / 2, y)
    } else if (row.align === 'right') {
      ctx.textAlign = 'right'
      ctx.fillText(row.text, width - margin, y)
    } else {
      ctx.textAlign = 'left'
      ctx.fillText(row.text, margin, y)
    }
    y += row.lh
  }

  const dataUrl = canvas.toDataURL('image/png')
  const base64 = dataUrl.split(',')[1]
  if (!base64) throw new Error('Failed to render receipt image')
  return base64
}

export function receiptDataFromSale(sale: any, shop: any): ReceiptData {
  const salePayments = (sale.payments ?? []).filter((p: any) => p.type === 'sale' || !p.type)
  return {
    shopName: shop?.shop_name ?? shop?.shopName,
    shopAddress: shop?.address ?? shop?.shop_address,
    shopPhone: shop?.phone ?? shop?.shop_phone,
    receiptFooter: shop?.receipt_footer ?? shop?.receiptFooter,
    invoiceNo: sale.invoice_no ?? String(sale.id ?? ''),
    createdAt: sale.created_at ?? new Date().toISOString(),
    cashierName: sale.user?.name ?? null,
    customerName: sale.customer?.name ?? null,
    customerPhone: sale.customer?.phone ?? null,
    items: (sale.items ?? []).map((item: any) => ({
      name: item.product?.name ?? 'ပစ္စည်း',
      unitName: item.unit?.name ?? null,
      quantity: item.quantity ?? 0,
      unitPrice: item.unit_price ?? 0,
      lineTotal: item.line_total ?? 0,
    })),
    subtotal: sale.subtotal ?? 0,
    discountAmount: sale.discount_amount ?? 0,
    grandTotal: sale.grand_total ?? 0,
    paidAmount: sale.paid_amount ?? 0,
    dueAmount: sale.due_amount ?? 0,
    changeAmount: sale.change_amount ?? 0,
    payments: salePayments.map((p: any) => ({ method: p.method ?? 'cash', amount: p.amount ?? 0 })),
    note: sale.note ?? null,
    saleId: sale.id,
  }
}

export type BatchVoucher = {
  invoiceNo: string
  createdAt: string
  cashierName?: string | null
  customerName?: string | null
  items: Array<{ name: string; quantity: number | string; unitPrice: number | string; lineTotal: number | string }>
  discountAmount?: number | string
  grandTotal: number | string
  payments: Array<{ method: string; amount: number | string }>
  changeAmount?: number | string
  dueAmount?: number | string
}

const batchMoney = (n: number | string) => Number(n || 0).toLocaleString()

export async function renderBatchVoucherPngBase64(voucher: BatchVoucher): Promise<string> {
  if (document.fonts?.ready) {
    try { await document.fonts.ready } catch { /* ignore */ }
  }
  const width = 384
  const margin = 12
  const contentWidth = width - margin * 2
  const lineHeight = 26
  const fontFamily = '"Pyidaungsu", "Noto Sans Myanmar", "Myanmar Text", system-ui, sans-serif'
  const regular = `400 20px ${fontFamily}`
  const bold = `700 22px ${fontFamily}`

  const measureCanvas = document.createElement('canvas')
  measureCanvas.width = width
  measureCanvas.height = 100
  const m = measureCanvas.getContext('2d')
  if (!m) throw new Error('Canvas not supported')

  type Row = { kind: 'text'; text: string; font: string; align: 'left' | 'center' | 'right'; lh: number }
    | { kind: 'pair'; left: string; right: string; font: string; lh: number }
    | { kind: 'hr'; lh: number }
    | { kind: 'gap'; lh: number }
  const rows: Row[] = []
  const pushWrapped = (text: string, font: string, align: 'left' | 'center' | 'right', lh: number, maxWidth = contentWidth) => {
    m.font = font
    for (const line of wrapText(m, text, maxWidth)) rows.push({ kind: 'text', text: line, font, align, lh })
  }
  const pushPair = (left: string, right: string, font = regular, lh = lineHeight) => {
    m.font = font
    const rightW = m.measureText(right).width
    const leftMax = Math.max(40, contentWidth - rightW - 12)
    const leftLines = wrapText(m, left, leftMax)
    rows.push({ kind: 'pair', left: leftLines[0] || '', right, font, lh })
    for (let i = 1; i < leftLines.length; i++) rows.push({ kind: 'text', text: leftLines[i], font, align: 'left', lh })
  }
  const hr = () => rows.push({ kind: 'hr', lh: 16 })
  const gap = (px = 6) => rows.push({ kind: 'gap', lh: px })

  pushWrapped(voucher.invoiceNo, bold, 'center', 28)
  pushPair('အချိန်', new Date(voucher.createdAt).toLocaleString(), regular, lineHeight)
  if (voucher.cashierName) pushPair('ရောင်းသူ', voucher.cashierName, regular, lineHeight)
  if (voucher.customerName) pushPair('ဝယ်သူ', voucher.customerName, regular, lineHeight)
  hr()
  for (const item of voucher.items) {
    pushWrapped(`${item.name}`, regular, 'left', lineHeight)
    pushPair(`  ${batchMoney(item.quantity)} x ${batchMoney(item.unitPrice)}`, batchMoney(item.lineTotal), regular, lineHeight)
  }
  hr()
  if (Number(voucher.discountAmount ?? 0) > 0) {
    pushPair('လျှော့ဈေး', `-${batchMoney(voucher.discountAmount ?? 0)}`, regular, lineHeight)
  }
  for (const p of voucher.payments) {
    pushPair(`ငွေ ${p.method}`, batchMoney(p.amount), regular, lineHeight)
  }
  if (Number(voucher.dueAmount ?? 0) > 0) {
    pushPair('အကြွေးကျန်', batchMoney(voucher.dueAmount ?? 0), regular, lineHeight)
  }
  if (Number(voucher.changeAmount ?? 0) > 0) {
    pushPair('ပြန်အမ်းငွေ', batchMoney(voucher.changeAmount ?? 0), regular, lineHeight)
  }
  pushPair('စုစုပေါင်း', batchMoney(voucher.grandTotal ?? 0), bold, 30)
  gap(10)

  const totalHeight = rows.reduce((sum, r) => sum + r.lh, 0) + margin * 2
  const canvas = document.createElement('canvas')
  canvas.width = width
  canvas.height = Math.max(100, Math.ceil(totalHeight))
  const ctx = canvas.getContext('2d')
  if (!ctx) throw new Error('Canvas not supported')
  ctx.fillStyle = '#ffffff'
  ctx.fillRect(0, 0, canvas.width, canvas.height)
  ctx.fillStyle = '#000000'
  ctx.textBaseline = 'top'
  let y = margin
  for (const row of rows) {
    if (row.kind === 'gap') { y += row.lh; continue }
    if (row.kind === 'hr') {
      const yy = y + Math.floor(row.lh / 2)
      ctx.strokeStyle = '#000'
      ctx.lineWidth = 2
      ctx.setLineDash([6, 4])
      ctx.beginPath()
      ctx.moveTo(margin, yy)
      ctx.lineTo(width - margin, yy)
      ctx.stroke()
      ctx.setLineDash([])
      y += row.lh
      continue
    }
    ctx.font = row.font
    ctx.fillStyle = '#000'
    ctx.textAlign = row.kind === 'pair' ? 'left' : row.align ?? 'left'
    if (row.kind === 'pair') {
      ctx.fillText(row.left, margin, y)
      ctx.textAlign = 'right'
      ctx.fillText(row.right, width - margin, y)
    } else {
      ctx.fillText(row.text, row.align === 'center' ? width / 2 : row.align === 'right' ? width - margin : margin, y)
    }
    y += row.lh
  }
  const dataUrl = canvas.toDataURL('image/png')
  const base64 = dataUrl.split(',')[1]
  if (!base64) throw new Error('Failed to render batch voucher image')
  return base64
}
