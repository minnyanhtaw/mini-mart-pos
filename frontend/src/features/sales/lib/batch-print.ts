export const BATCH_GROUP_MAX_HEIGHT_PX = 6000
export const BATCH_CHECKPOINT_STORAGE_KEY = 'mini-mart-today-batch-checkpoint'

export type BatchRangeMode = 'continue' | 'all'

export type BatchSaleRef = {
  id: number
  created_at: string
  invoice_no: string
}

export type BatchCheckpoint = {
  date: string
  createdAt: string
  saleId: number
  invoiceNo: string
}

export function localBusinessDate(date: Date = new Date()): string {
  const y = date.getFullYear()
  const m = String(date.getMonth() + 1).padStart(2, '0')
  const d = String(date.getDate()).padStart(2, '0')
  return `${y}-${m}-${d}`
}

export function batchSeparatorGapPx(paperWidthMm: number): number {
  return Number(paperWidthMm) === 58 ? 12 : 16
}

export function planBatchPrintGroups(
  heights: number[],
  options?: { maxHeightPx?: number; gapPx?: number },
): number[][] {
  const maxHeightPx = Math.max(1, Math.floor(options?.maxHeightPx ?? BATCH_GROUP_MAX_HEIGHT_PX))
  const gapPx = Math.max(0, Math.floor(options?.gapPx ?? 0))
  const groups: number[][] = []
  let current: number[] = []
  let currentHeight = 0

  for (let i = 0; i < heights.length; i++) {
    const h = Math.max(1, Math.ceil(Number(heights[i]) || 0))
    const added = current.length === 0 ? h : gapPx + h
    if (current.length > 0 && currentHeight + added > maxHeightPx) {
      groups.push(current)
      current = [i]
      currentHeight = h
    } else {
      current.push(i)
      currentHeight += added
    }
  }

  if (current.length > 0) groups.push(current)
  return groups
}

export function compareSalesChronologically(a: BatchSaleRef, b: BatchSaleRef): number {
  const ca = String(a.created_at)
  const cb = String(b.created_at)
  if (ca < cb) return -1
  if (ca > cb) return 1
  return Number(a.id) - Number(b.id)
}

export function sortSalesChronologically<T extends BatchSaleRef>(sales: T[]): T[] {
  return sales.slice().sort(compareSalesChronologically)
}

export function isPositionAfter(createdAt: string, saleId: number, otherCreatedAt: string, otherSaleId: number): boolean {
  if (createdAt !== otherCreatedAt) return createdAt > otherCreatedAt
  return saleId > otherSaleId
}

export function checkpointForDate(checkpoint: BatchCheckpoint | null, today: string): BatchCheckpoint | null {
  return checkpoint && checkpoint.date === today ? checkpoint : null
}

export function selectBatchSalesToPrint<T extends BatchSaleRef>(
  sales: T[],
  options: { mode: BatchRangeMode; today: string; checkpoint: BatchCheckpoint | null },
): T[] {
  const sorted = sortSalesChronologically(sales)
  if (options.mode === 'all') return sorted
  const checkpoint = checkpointForDate(options.checkpoint, options.today)
  if (!checkpoint) return sorted
  return sorted.filter((s) => isPositionAfter(String(s.created_at), Number(s.id), checkpoint.createdAt, checkpoint.saleId))
}

export function nextCheckpointAfterRun(
  attempted: BatchSaleRef[],
  failedIds: Set<number>,
  existing: BatchCheckpoint | null,
  today: string,
): BatchCheckpoint | null {
  const base = checkpointForDate(existing, today)
  const sorted = sortSalesChronologically(attempted)
  if (sorted.length === 0) return base

  const firstFailIdx = sorted.findIndex((s) => failedIds.has(s.id))
  const lastConfirmed = firstFailIdx === -1
    ? sorted[sorted.length - 1]
    : firstFailIdx > 0
      ? sorted[firstFailIdx - 1]
      : null
  if (!lastConfirmed) return base

  const candidate: BatchCheckpoint = {
    date: today,
    createdAt: String(lastConfirmed.created_at),
    saleId: Number(lastConfirmed.id),
    invoiceNo: String(lastConfirmed.invoice_no ?? ''),
  }
  if (base && !isPositionAfter(candidate.createdAt, candidate.saleId, base.createdAt, base.saleId)) {
    return base
  }
  return candidate
}

export function parseBatchCheckpoint(raw: string | null, today: string): BatchCheckpoint | null {
  if (!raw) return null
  try {
    const obj = JSON.parse(raw) as Record<string, unknown> | null
    if (!obj || typeof obj !== 'object') return null
    if (obj.date !== today) return null
    const saleId = Number(obj.saleId)
    if (!Number.isInteger(saleId) || saleId <= 0) return null
    if (typeof obj.createdAt !== 'string' || !obj.createdAt) return null
    return {
      date: today,
      createdAt: obj.createdAt,
      saleId,
      invoiceNo: typeof obj.invoiceNo === 'string' ? obj.invoiceNo : '',
    }
  } catch {
    return null
  }
}

export function loadBatchCheckpoint(today: string): BatchCheckpoint | null {
  try {
    if (typeof globalThis.localStorage === 'undefined') return null
    return parseBatchCheckpoint(globalThis.localStorage.getItem(BATCH_CHECKPOINT_STORAGE_KEY), today)
  } catch {
    return null
  }
}

export function saveBatchCheckpoint(checkpoint: BatchCheckpoint): void {
  try {
    if (typeof globalThis.localStorage === 'undefined') return
    globalThis.localStorage.setItem(BATCH_CHECKPOINT_STORAGE_KEY, JSON.stringify(checkpoint))
  } catch {
    // Ignore storage write failures; in-memory state still tracks progress.
  }
}

export function buildBatchPrintHtml(imagesBase64: string[], paperWidthMm: number): string {
  const widthMm = Number(paperWidthMm) === 58 ? 58 : 80
  const parts = imagesBase64
    .map((b64) => String(b64).replace(/^data:image\/png;base64,/, '').replace(/[^A-Za-z0-9+/=]/g, ''))
    .filter(Boolean)
    .map((clean) => `<div class="voucher"><img src="data:image/png;base64,${clean}" /></div>`)
    .join('')
  const css = [
    `@page{size:${widthMm}mm auto;margin:0}`,
    `html,body{margin:0;padding:0;background:#fff;width:${widthMm}mm}`,
    `.voucher{width:${widthMm}mm;max-width:100%;margin:0;padding:0 0 2mm 0;border-bottom:1px dashed #000;break-inside:avoid;page-break-inside:avoid}`,
    '.voucher:last-child{border-bottom:0;padding-bottom:2mm}',
    'img{display:block;width:100%;height:auto;margin:0;padding:0}',
  ].join('')
  return `<html><head><meta charset="utf-8"><title>Print Vouchers</title><style>${css}</style></head><body>${parts}</body></html>`
}
