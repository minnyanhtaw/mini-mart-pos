export const BATCH_GROUP_MAX_HEIGHT_PX = 6000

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
  options?: { maxHeightPx?: number; cutEach?: boolean; gapPx?: number },
): number[][] {
  const maxHeightPx = Math.max(1, Math.floor(options?.maxHeightPx ?? BATCH_GROUP_MAX_HEIGHT_PX))
  const cutEach = options?.cutEach ?? false
  const gapPx = Math.max(0, Math.floor(options?.gapPx ?? 0))
  const groups: number[][] = []
  let current: number[] = []
  let currentHeight = 0

  for (let i = 0; i < heights.length; i++) {
    const h = Math.max(1, Math.ceil(Number(heights[i]) || 0))
    if (cutEach) {
      groups.push([i])
      continue
    }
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
