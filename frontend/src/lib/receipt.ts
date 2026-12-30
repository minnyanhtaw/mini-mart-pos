import JsBarcode from 'jsbarcode'
import QRCode from 'qrcode'
import fallbackLogoAsset from '@/assets/apple-touch-icon.png'
import { resolveImageUrl } from './api'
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
  logoUrl?: string | null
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

export function tenderedPaidAmount(sale: {
  paid_amount?: unknown
  grand_total?: unknown
  change_amount?: unknown
}): number {
  const paid = Number(sale.paid_amount ?? 0)
  const grand = Number(sale.grand_total ?? 0)
  const change = Number(sale.change_amount ?? 0)
  if (change > 0 && paid <= grand) return paid + change
  return paid
}

export function logoSizePercent(logoWidthPercent?: number | null): number {
  const raw = Number(logoWidthPercent)
  if (!Number.isFinite(raw) || raw <= 0) return 50
  return Math.min(100, Math.max(20, raw))
}

export function shopLogoUrl(shop: unknown): string {
  const s = (shop ?? {}) as Record<string, unknown>
  const full = s.shop_logo_url ?? s.shopLogoUrl
  if (typeof full === 'string' && /^https?:\/\//i.test(full)) return full
  const candidate =
    (typeof full === 'string' && full.startsWith('/') ? full : '') ||
    (typeof s.shop_logo === 'string' ? s.shop_logo : '') ||
    (typeof s.shopLogo === 'string' ? s.shopLogo : '')
  if (!candidate) return ''
  if (/^https?:\/\//i.test(candidate)) return candidate
  const cleaned = candidate.replace(/^\/+/, '').replace(/^storage\//, '')
  return resolveImageUrl(cleaned)
}

export function defaultReceiptLogoUrl(): string {
  if (typeof window === 'undefined') return fallbackLogoAsset
  try {
    return new URL(fallbackLogoAsset, window.location.href).href
  } catch {
    return fallbackLogoAsset
  }
}

function loadImageSrc(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image()
    img.onload = () => resolve(img)
    img.onerror = () => reject(new Error('Failed to load image'))
    img.src = src
  })
}

async function fetchImageBlob(src: string): Promise<HTMLImageElement> {
  const res = await fetch(src, { mode: 'cors' })
  if (!res.ok) throw new Error(`Logo fetch failed (${res.status})`)
  const blob = await res.blob()
  const objectUrl = URL.createObjectURL(blob)
  try {
    return await loadImageSrc(objectUrl)
  } finally {
    URL.revokeObjectURL(objectUrl)
  }
}

async function loadLogoImage(logoUrl?: string | null): Promise<HTMLImageElement | null> {
  const candidates = [
    ...(logoUrl && logoUrl.trim() ? [logoUrl.trim()] : []),
    defaultReceiptLogoUrl(),
  ]
  for (const url of candidates) {
    try {
      return url.startsWith('data:') ? await loadImageSrc(url) : await fetchImageBlob(url)
    } catch {
      continue
    }
  }
  return null
}

export async function renderLogoDataUrl(
  logoUrl?: string | null,
  maxWidth = 260,
  maxHeight = 120,
): Promise<string | null> {
  try {
    const img = await loadLogoImage(logoUrl)
    if (!img || !img.naturalWidth || !img.naturalHeight) return null
    const scale = Math.min(1, maxWidth / img.naturalWidth, maxHeight / img.naturalHeight)
    const w = Math.max(1, Math.round(img.naturalWidth * scale))
    const h = Math.max(1, Math.round(img.naturalHeight * scale))
    const canvas = document.createElement('canvas')
    canvas.width = w
    canvas.height = h
    const ctx = canvas.getContext('2d')
    if (!ctx) return null
    ctx.fillStyle = '#ffffff'
    ctx.fillRect(0, 0, w, h)
    ctx.drawImage(img, 0, 0, w, h)
    return canvas.toDataURL('image/png')
  } catch {
    return null
  }
}

function renderBarcodeCanvas(value: string, maxWidth: number): HTMLCanvasElement | null {
  const text = String(value ?? '').trim()
  if (!text) return null
  try {
    const raw = document.createElement('canvas')
    JsBarcode(raw, text, {
      format: 'CODE128',
      displayValue: true,
      font: 'monospace',
      fontSize: 18,
      textMargin: 4,
      height: 44,
      margin: 6,
      lineColor: '#000000',
      background: '#ffffff',
    })
    const w = Math.max(1, Math.min(raw.width, maxWidth))
    const h = Math.max(1, Math.round((raw.height * w) / raw.width))
    const out = document.createElement('canvas')
    out.width = w
    out.height = h
    const ctx = out.getContext('2d')
    if (!ctx) return raw
    ctx.fillStyle = '#ffffff'
    ctx.fillRect(0, 0, w, h)
    ctx.imageSmoothingEnabled = false
    ctx.drawImage(raw, 0, 0, w, h)
    return out
  } catch {
    return null
  }
}

async function renderQrCanvas(value: string, size: number): Promise<HTMLCanvasElement | null> {
  const text = String(value ?? '').trim()
  if (!text) return null
  try {
    const canvas = document.createElement('canvas')
    await QRCode.toCanvas(canvas, text, {
      width: size,
      margin: 1,
      errorCorrectionLevel: 'M',
      color: { dark: '#000000', light: '#ffffff' },
    })
    return canvas
  } catch {
    return null
  }
}

export function renderBarcodeDataUrl(value: string, maxWidth: number): string | null {
  return renderBarcodeCanvas(value, maxWidth)?.toDataURL('image/png') ?? null
}

export async function renderQrDataUrl(value: string, size: number): Promise<string | null> {
  return (await renderQrCanvas(value, size))?.toDataURL('image/png') ?? null
}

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
    | { kind: 'image'; img: HTMLCanvasElement; lh: number; padTop: number; smooth: boolean }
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
  const pushImage = (img: HTMLCanvasElement, padTop = 4, padBottom = 8, smooth = false) => {
    rows.push({ kind: 'image', img, lh: padTop + img.height + padBottom, padTop, smooth })
  }

  if (config.printLogo) {
    const logoImg = await loadLogoImage(data.logoUrl)
    if (logoImg && logoImg.naturalWidth && logoImg.naturalHeight) {
      const maxSide = Math.max(1, Math.round((contentWidth * logoSizePercent(config.logoWidthPercent)) / 100))
      const scale = Math.min(maxSide / logoImg.naturalWidth, maxSide / logoImg.naturalHeight)
      const w = Math.max(1, Math.round(logoImg.naturalWidth * scale))
      const h = Math.max(1, Math.round(logoImg.naturalHeight * scale))
      const lc = document.createElement('canvas')
      lc.width = w
      lc.height = h
      const lctx = lc.getContext('2d')
      if (lctx) {
        lctx.fillStyle = '#ffffff'
        lctx.fillRect(0, 0, w, h)
        lctx.drawImage(logoImg, 0, 0, w, h)
        pushImage(lc, 2, 8, true)
      }
    }
  }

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
  if (config.showBarcode) {
    const bcCanvas = renderBarcodeCanvas(data.invoiceNo, contentWidth)
    if (bcCanvas) pushImage(bcCanvas, 8, 6, false)
  }
  if (config.showQr) {
    const qrCanvas = await renderQrCanvas(data.invoiceNo, Math.min(180, contentWidth))
    if (qrCanvas) pushImage(qrCanvas, 6, 8, false)
  }
  const footer = (config.receiptFooter || data.receiptFooter || '').trim()
  if (footer) { gap(4); pushWrapped(footer, small, 'center', smallLineHeight) }
  gap(6)
  pushWrapped('ဝယ်ယူအားပေးမှုအတွက် ကျေးဇူးတင်ပါသည်', smallBold, 'center', smallLineHeight)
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
    if (row.kind === 'image') {
      const dx = Math.round((width - row.img.width) / 2)
      const dy = y + row.padTop
      ctx.save()
      ctx.imageSmoothingEnabled = row.smooth
      ctx.drawImage(row.img, dx, dy, row.img.width, row.img.height)
      ctx.restore()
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
    logoUrl: shopLogoUrl(shop) || null,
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
    paidAmount: tenderedPaidAmount(sale),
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

export type RenderedBatchVoucher = {
  base64: string
  width: number
  height: number
}

export async function renderBatchVoucherPngBase64(
  voucher: BatchVoucher,
  paperWidthMm: 58 | 80 = 80,
): Promise<RenderedBatchVoucher> {
  if (document.fonts?.ready) {
    try { await document.fonts.ready } catch { /* ignore */ }
  }
  const width = paperWidthMm === 58 ? 384 : 576
  const margin = paperWidthMm === 58 ? 12 : 20
  const contentWidth = width - margin * 2
  const lineHeight = paperWidthMm === 58 ? 24 : 28
  const fontFamily = '"Pyidaungsu", "Noto Sans Myanmar", "Myanmar Text", system-ui, sans-serif'
  const regular = `400 ${paperWidthMm === 58 ? 18 : 23}px ${fontFamily}`
  const bold = `700 ${paperWidthMm === 58 ? 20 : 26}px ${fontFamily}`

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
  const hr = () => rows.push({ kind: 'hr', lh: paperWidthMm === 58 ? 16 : 18 })
  const gap = (px = 6) => rows.push({ kind: 'gap', lh: px })

  pushWrapped(voucher.invoiceNo, bold, 'center', paperWidthMm === 58 ? 24 : 30)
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
  pushPair('စုစုပေါင်း', batchMoney(voucher.grandTotal ?? 0), bold, paperWidthMm === 58 ? 30 : 36)
  gap(4)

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
  return { base64, width: canvas.width, height: canvas.height }
}

export async function combineVoucherPngBase64(
  parts: RenderedBatchVoucher[],
  paperWidthMm: 58 | 80,
  gapPx = paperWidthMm === 58 ? 12 : 16,
): Promise<RenderedBatchVoucher> {
  if (parts.length === 0) throw new Error('No vouchers to combine')
  const width = paperWidthMm === 58 ? 384 : 576
  const margin = paperWidthMm === 58 ? 12 : 20
  const images: HTMLImageElement[] = []
  for (const part of parts) {
    const src = part.base64.startsWith('data:') ? part.base64 : `data:image/png;base64,${part.base64}`
    images.push(await loadImageSrc(src))
  }

  const totalHeight = parts.reduce((sum, p) => sum + p.height, 0) + Math.max(0, parts.length - 1) * gapPx
  const canvas = document.createElement('canvas')
  canvas.width = width
  canvas.height = Math.ceil(totalHeight)
  const ctx = canvas.getContext('2d')
  if (!ctx) throw new Error('Canvas not supported')
  ctx.fillStyle = '#ffffff'
  ctx.fillRect(0, 0, canvas.width, canvas.height)

  let y = 0
  for (let i = 0; i < parts.length; i++) {
    const part = parts[i]
    const img = images[i]
    ctx.drawImage(img, 0, y, width, part.height)
    y += part.height
    if (i < parts.length - 1) {
      const yy = Math.round(y + gapPx / 2)
      ctx.strokeStyle = '#000'
      ctx.lineWidth = 1
      ctx.setLineDash([4, 4])
      ctx.beginPath()
      ctx.moveTo(margin, yy)
      ctx.lineTo(width - margin, yy)
      ctx.stroke()
      ctx.setLineDash([])
      y += gapPx
    }
  }

  const dataUrl = canvas.toDataURL('image/png')
  const base64 = dataUrl.split(',')[1]
  if (!base64) throw new Error('Failed to combine batch voucher images')
  return { base64, width: canvas.width, height: canvas.height }
}
