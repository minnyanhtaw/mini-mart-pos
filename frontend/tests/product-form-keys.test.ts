import test from 'node:test'
import assert from 'node:assert/strict'
import { isProductFormBarcodeField } from '../src/lib/product-form-keys.ts'

class FakeInput {
  dataset: Record<string, string>
  constructor(dataset: Record<string, string> = {}) { this.dataset = dataset }
}

function withHtmlInput<T>(fn: () => T): T {
  const previous = (globalThis as any).HTMLInputElement
  ;(globalThis as any).HTMLInputElement = FakeInput
  try { return fn() } finally { (globalThis as any).HTMLInputElement = previous }
}

test('base and unit barcode inputs are recognized as Product Form barcode fields', () => {
  withHtmlInput(() => {
    assert.equal(isProductFormBarcodeField(new FakeInput({ barcodeField: 'true' })), true)
    assert.equal(isProductFormBarcodeField(new FakeInput({ barcodeField: 'false' })), false)
  })
})

test('non-barcode inputs are not blocked from Enter-to-submit', () => {
  withHtmlInput(() => {
    assert.equal(isProductFormBarcodeField(new FakeInput()), false)
    assert.equal(isProductFormBarcodeField(new FakeInput({ 'data-barcode-field': 'true' })), false)
    assert.equal(isProductFormBarcodeField(null), false)
    assert.equal(isProductFormBarcodeField({ dataset: { barcodeField: 'true' } }), false)
  })
})

test('non-browser environment never treats a target as a barcode field', () => {
  const previous = (globalThis as any).HTMLInputElement
  ;(globalThis as any).HTMLInputElement = undefined
  try {
    assert.equal(isProductFormBarcodeField({ dataset: { barcodeField: 'true' } }), false)
  } finally {
    (globalThis as any).HTMLInputElement = previous
  }
})
