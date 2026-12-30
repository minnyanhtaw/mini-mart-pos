import test from 'node:test'
import assert from 'node:assert/strict'
import {
  batchSeparatorGapPx,
  buildBatchPrintHtml,
  localBusinessDate,
  nextCheckpointAfterRun,
  parseBatchCheckpoint,
  planBatchPrintGroups,
  selectBatchSalesToPrint,
  sortSalesChronologically,
  type BatchCheckpoint,
} from '../src/features/sales/lib/batch-print.ts'

const today = '2026-12-30'
const mkSale = (id: number, createdAt: string, invoiceNo = `INV-${id}`) => ({ id, created_at: createdAt, invoice_no: invoiceNo })

test('planBatchPrintGroups packs consecutive vouchers within maxHeightPx including gapPx', () => {
  const heights = [500, 500, 500, 500]
  const groups = planBatchPrintGroups(heights, { maxHeightPx: 1050, gapPx: 20 })
  assert.deepEqual(groups, [[0, 1], [2, 3]])
  for (const group of groups) {
    const total = group.reduce((sum, idx) => sum + heights[idx], 0) + Math.max(0, group.length - 1) * 20
    assert.ok(total <= 1050)
  }
})

test('planBatchPrintGroups keeps an oversized single voucher in its own non-empty group', () => {
  assert.deepEqual(planBatchPrintGroups([300, 9000, 300], { maxHeightPx: 1000, gapPx: 20 }), [[0], [1], [2]])
  assert.deepEqual(planBatchPrintGroups([], { maxHeightPx: 1000 }), [])
})

test('planBatchPrintGroups coerces invalid or tiny heights safely', () => {
  assert.deepEqual(planBatchPrintGroups([0, Number.NaN, -10], { maxHeightPx: 10, gapPx: 2 }), [[0, 1, 2]])
})

test('batchSeparatorGapPx scales with paper width', () => {
  assert.equal(batchSeparatorGapPx(58), 12)
  assert.equal(batchSeparatorGapPx(80), 16)
})

test('sortSalesChronologically orders oldest first and breaks created_at ties by id', () => {
  const sales = [
    mkSale(12, '2026-12-30T09:00:00.000000Z'),
    mkSale(3, '2026-12-30T08:00:00.000000Z'),
    mkSale(2, '2026-12-30T09:00:00.000000Z'),
    mkSale(1, '2026-12-30T07:00:00.000000Z'),
  ]
  const sorted = sortSalesChronologically(sales)
  assert.deepEqual(sorted.map((s) => s.id), [1, 3, 2, 12])
  assert.deepEqual(sales.map((s) => s.id), [12, 3, 2, 1])
})

test('Continue mode returns all sales when there is no checkpoint and only later sales when checkpoint exists', () => {
  const sales = [
    mkSale(1, '2026-12-30T08:00:00Z'),
    mkSale(2, '2026-12-30T09:00:00Z'),
    mkSale(3, '2026-12-30T10:00:00Z'),
  ]
  assert.deepEqual(
    selectBatchSalesToPrint(sales, { mode: 'continue', today, checkpoint: null }).map((s) => s.id),
    [1, 2, 3],
  )
  const checkpoint: BatchCheckpoint = { date: today, createdAt: '2026-12-30T09:00:00Z', saleId: 2, invoiceNo: 'INV-2' }
  assert.deepEqual(
    selectBatchSalesToPrint(sales, { mode: 'continue', today, checkpoint }).map((s) => s.id),
    [3],
  )
  assert.deepEqual(
    selectBatchSalesToPrint(sales, { mode: 'continue', today, checkpoint: { ...checkpoint, date: '2026-12-29' } }).map((s) => s.id),
    [1, 2, 3],
  )
})

test('From first of today mode returns all today sales regardless of checkpoint', () => {
  const sales = [mkSale(3, '2026-12-30T10:00:00Z'), mkSale(1, '2026-12-30T08:00:00Z'), mkSale(2, '2026-12-30T09:00:00Z')]
  const checkpoint: BatchCheckpoint = { date: today, createdAt: '2026-12-30T09:00:00Z', saleId: 2, invoiceNo: 'INV-2' }
  assert.deepEqual(
    selectBatchSalesToPrint(sales, { mode: 'all', today, checkpoint }).map((s) => s.id),
    [1, 2, 3],
  )
})

test('nextCheckpointAfterRun advances to last sale when all succeed', () => {
  const attempted = [mkSale(1, '2026-12-30T08:00:00Z'), mkSale(2, '2026-12-30T09:00:00Z')]
  assert.deepEqual(nextCheckpointAfterRun(attempted, new Set(), null, today), {
    date: today,
    createdAt: '2026-12-30T09:00:00Z',
    saleId: 2,
    invoiceNo: 'INV-2',
  })
})

test('nextCheckpointAfterRun stops before earliest failure so next Continue retries failed and unattempted vouchers without reprinting successes', () => {
  const attempted = [
    mkSale(1, '2026-12-30T08:00:00Z'),
    mkSale(2, '2026-12-30T09:00:00Z'),
    mkSale(3, '2026-12-30T10:00:00Z'),
    mkSale(4, '2026-12-30T11:00:00Z'),
  ]
  const cp = nextCheckpointAfterRun(attempted, new Set([3]), null, today)
  assert.equal(cp?.saleId, 2)
  const nextBatch = selectBatchSalesToPrint(attempted, { mode: 'continue', today, checkpoint: cp })
  assert.deepEqual(nextBatch.map((s) => s.id), [3, 4])
})

test('nextCheckpointAfterRun never regresses an existing checkpoint and stays unchanged when all fail', () => {
  const existing: BatchCheckpoint = { date: today, createdAt: '2026-12-30T10:00:00Z', saleId: 3, invoiceNo: 'INV-3' }
  const olderAttempt = [mkSale(1, '2026-12-30T08:00:00Z'), mkSale(2, '2026-12-30T09:00:00Z')]
  assert.deepEqual(nextCheckpointAfterRun(olderAttempt, new Set(), existing, today), existing)

  const attempted = [mkSale(4, '2026-12-30T11:00:00Z'), mkSale(5, '2026-12-30T12:00:00Z')]
  assert.deepEqual(nextCheckpointAfterRun(attempted, new Set([4, 5]), existing, today), existing)
  assert.deepEqual(nextCheckpointAfterRun(attempted, new Set([4]), existing, today)?.saleId, 3)
  assert.equal(nextCheckpointAfterRun([mkSale(4, '2026-12-30T11:00:00Z')], new Set(), existing, today)?.saleId, 4)
})

test('nextCheckpointAfterRun handles partial Retry Failed subsets safely', () => {
  const existing: BatchCheckpoint = { date: today, createdAt: '2026-12-30T08:00:00Z', saleId: 1, invoiceNo: 'INV-1' }
  const retryTwo = [mkSale(2, '2026-12-30T09:00:00Z'), mkSale(3, '2026-12-30T10:00:00Z')]
  const partial = nextCheckpointAfterRun(retryTwo, new Set([3]), existing, today)
  assert.equal(partial?.saleId, 2)
  const allSales = [mkSale(1, '2026-12-30T08:00:00Z'), ...retryTwo, mkSale(4, '2026-12-30T11:00:00Z')]
  assert.deepEqual(
    selectBatchSalesToPrint(allSales, { mode: 'continue', today, checkpoint: partial }).map((s) => s.id),
    [3, 4],
  )
})

test('parseBatchCheckpoint validates JSON, date, and fields', () => {
  const valid: BatchCheckpoint = { date: today, createdAt: '2026-12-30T09:00:00Z', saleId: 5, invoiceNo: 'INV-5' }
  assert.deepEqual(parseBatchCheckpoint(JSON.stringify(valid), today), valid)
  assert.equal(parseBatchCheckpoint(null, today), null)
  assert.equal(parseBatchCheckpoint('not-json', today), null)
  assert.equal(parseBatchCheckpoint('null', today), null)
  assert.equal(parseBatchCheckpoint(JSON.stringify({ ...valid, date: '2026-12-29' }), today), null)
  assert.equal(parseBatchCheckpoint(JSON.stringify({ ...valid, saleId: 0 }), today), null)
  assert.equal(parseBatchCheckpoint(JSON.stringify({ ...valid, createdAt: '' }), today), null)
  assert.deepEqual(parseBatchCheckpoint(JSON.stringify({ ...valid, invoiceNo: undefined }), today), { ...valid, invoiceNo: '' })
})

test('buildBatchPrintHtml sizes vouchers to configured paper without 600px stretching or page breaks inside vouchers', () => {
  const html = buildBatchPrintHtml(['AAAA', 'BBBB'], 80)
  assert.ok(html.includes('@page{size:80mm auto;margin:0}'))
  assert.ok(html.includes('.voucher{width:80mm;max-width:100%'))
  assert.ok(html.includes('break-inside:avoid;page-break-inside:avoid'))
  assert.ok(html.includes('img{display:block;width:100%;height:auto;margin:0;padding:0}'))
  assert.ok(!html.includes('max-width:600px'))
  assert.ok(html.includes('<div class="voucher"><img src="data:image/png;base64,AAAA" /></div>'))
  assert.ok(html.includes('<div class="voucher"><img src="data:image/png;base64,BBBB" /></div>'))

  const html58 = buildBatchPrintHtml(['AAAA'], 58)
  assert.ok(html58.includes('@page{size:58mm auto;margin:0}'))
  assert.ok(html58.includes('.voucher{width:58mm;max-width:100%'))
})

test('buildBatchPrintHtml strips data URI prefix and non-base64 characters safely', () => {
  const html = buildBatchPrintHtml(['data:image/png;base64,AB"C<+D==', '', '   '], 80)
  assert.equal((html.match(/<div class="voucher">/g) ?? []).length, 1)
  assert.ok(html.includes('src="data:image/png;base64,ABC+D=="'))
  assert.ok(!html.includes('<"'))
})

test('localBusinessDate uses local calendar date rather than UTC ISO date', () => {
  assert.equal(localBusinessDate(new Date(2026, 11, 30, 0, 15)), '2026-12-30')
  assert.equal(localBusinessDate(new Date(2026, 0, 5, 23, 59)), '2026-01-05')
})
