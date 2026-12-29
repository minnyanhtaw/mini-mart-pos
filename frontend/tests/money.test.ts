import test from 'node:test'
import assert from 'node:assert/strict'
import { divideCostByInt, formatMmk, multiplyCostByInt } from '../src/lib/money.ts'

test('formatMmk formats strings and numbers with up to 2 decimals and never renders NaN', () => {
  assert.equal(formatMmk('833.3333333333'), '833.33')
  assert.equal(formatMmk('4999.9999999998'), '5,000')
  assert.equal(formatMmk('166.6666666667'), '166.67')
  assert.equal(formatMmk('1200'), '1,200')
  assert.equal(formatMmk('1234.5'), '1,234.5')
  assert.equal(formatMmk('0'), '0')
  assert.equal(formatMmk('-516.67'), '-516.67')
  assert.equal(formatMmk(2500), '2,500')
  assert.equal(formatMmk(null), '0')
  assert.equal(formatMmk(undefined), '0')
  assert.equal(formatMmk(''), '0')
  assert.equal(formatMmk('abc'), '0')
  assert.equal(formatMmk(Number.NaN), '0')
  assert.equal(formatMmk(Infinity), '0')
  assert.equal(formatMmk('833.3333333333', 4), '833.3333')
})

test('multiplyCostByInt computes exact decimal string products without float drift', () => {
  assert.equal(multiplyCostByInt('833.3333333333', 6), '4999.9999999998')
  assert.equal(multiplyCostByInt('833.3333333333', 3), '2499.9999999999')
  assert.equal(multiplyCostByInt('833.3333333333', 12), '9999.9999999996')
  assert.equal(multiplyCostByInt('258.3333333333', 12), '3099.9999999996')
  assert.equal(multiplyCostByInt('258.3333333333', 10), '2583.333333333')
  assert.equal(multiplyCostByInt('123.45', 100), '12345')
  assert.equal(multiplyCostByInt('5000', 2), '10000')
  assert.equal(multiplyCostByInt('0', 6), '0')
  assert.equal(multiplyCostByInt(null, 6), '0')
  assert.equal(multiplyCostByInt('833.3333333333', -3), '-2499.9999999999')
})

test('divideCostByInt divides to scale 10 half up with canonical string output', () => {
  assert.equal(divideCostByInt('5000', 6), '833.3333333333')
  assert.equal(divideCostByInt('3100', 12), '258.3333333333')
  assert.equal(divideCostByInt('12345', 100), '123.45')
  assert.equal(divideCostByInt('12600', 6), '2100')
  assert.equal(divideCostByInt('12000', 6), '2000')
  assert.equal(divideCostByInt('9999', 6), '1666.5')
  assert.equal(divideCostByInt('3000', 12), '250')
  assert.equal(divideCostByInt('0', 6), '0')
  assert.equal(divideCostByInt('', 6), '0')
  assert.equal(divideCostByInt('1', 0), '1')
})
