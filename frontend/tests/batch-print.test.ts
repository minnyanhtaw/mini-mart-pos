import test from 'node:test'
import assert from 'node:assert/strict'
import {
  batchSeparatorGapPx,
  buildBatchPrintHtml,
  localBusinessDate,
  planBatchPrintGroups,
} from '../src/features/sales/lib/batch-print.ts'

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
  const groups = planBatchPrintGroups([300, 9000, 300], { maxHeightPx: 1000, gapPx: 20 })
  assert.deepEqual(groups, [[0], [1], [2]])
  assert.deepEqual(planBatchPrintGroups([], { maxHeightPx: 1000 }), [])
})

test('planBatchPrintGroups coerces invalid or tiny heights safely', () => {
  const groups = planBatchPrintGroups([0, Number.NaN, -10], { maxHeightPx: 10, gapPx: 2 })
  assert.deepEqual(groups, [[0, 1, 2]])
})

test('planBatchPrintGroups returns one group per voucher when cutEach is true', () => {
  assert.deepEqual(
    planBatchPrintGroups([400, 400, 400], { maxHeightPx: 5000, cutEach: true, gapPx: 16 }),
    [[0], [1], [2]],
  )
})

test('batchSeparatorGapPx scales with paper width', () => {
  assert.equal(batchSeparatorGapPx(58), 12)
  assert.equal(batchSeparatorGapPx(80), 16)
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
