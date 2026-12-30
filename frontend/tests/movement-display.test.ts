import test from 'node:test'
import assert from 'node:assert/strict'
import { movementCostText, movementQuantityText } from '../src/features/inventory/lib/movement-display.ts'

const product = {
  id: 1,
  name: 'သောက်ရေ',
  sku: 'MM1',
  unit_id: 1,
  unit: { id: 1, name: 'ပုလင်း' },
}

test('first purchase in card keeps showing 5,000 per card alongside 1,000 base cost after a later restock at 6,000', () => {
  const opening = {
    id: 1,
    product_id: 1,
    type: 'opening',
    quantity: '10',
    unit_cost: '1000',
    entry_conversion: 5,
    purchase_unit_cost: 5000,
    purchase_quantity: 2,
    unit: { id: 2, name: 'ကတ်' },
    product,
    created_at: '2026-12-29T00:00:00Z',
  }
  assert.deepEqual(movementCostText(opening), {
    primary: '5,000 ကျပ် / ၁ ကတ်',
    secondary: 'အခြေခံ 1,000 ကျပ် / ၁ ပုလင်း',
  })
  assert.deepEqual(movementQuantityText(opening), {
    primary: '+2 ကတ်',
    secondary: '+10 ပုလင်း',
    negative: false,
  })

  const restock = {
    ...opening,
    id: 3,
    type: 'in',
    quantity: '15',
    unit_cost: '1200',
    purchase_unit_cost: 6000,
    purchase_quantity: 3,
  }
  assert.deepEqual(movementCostText(restock), {
    primary: '6,000 ကျပ် / ၁ ကတ်',
    secondary: 'အခြေခံ 1,200 ကျပ် / ၁ ပုလင်း',
  })
  assert.deepEqual(movementQuantityText(restock), {
    primary: '+3 ကတ်',
    secondary: '+15 ပုလင်း',
    negative: false,
  })
})

test('sale movements display snapshotted unit cost and base quantity without pack conversion', () => {
  const sale = {
    id: 2,
    product_id: 1,
    type: 'sale',
    quantity: '-5',
    unit_cost: '1200',
    entry_conversion: 1,
    purchase_unit_cost: 1200,
    purchase_quantity: -5,
    unit: null,
    product: { ...product, purchase_price: 1200 },
    created_at: '2026-12-29T00:00:00Z',
  }
  assert.deepEqual(movementCostText(sale), { primary: '1,200 ကျပ်' })
  assert.deepEqual(movementQuantityText(sale), { primary: '-5 ပုလင်း', negative: true })
})

test('base-unit restock shows unit price without duplicate base subline', () => {
  const movement = {
    id: 4,
    product_id: 1,
    type: 'in',
    quantity: '5',
    unit_cost: '1200',
    entry_conversion: 1,
    purchase_unit_cost: 1200,
    purchase_quantity: 5,
    unit: { id: 1, name: 'ပုလင်း' },
    product,
    created_at: '2026-12-29T00:00:00Z',
  }
  assert.deepEqual(movementCostText(movement), { primary: '1,200 ကျပ် / ၁ ပုလင်း', secondary: undefined })
  assert.deepEqual(movementQuantityText(movement), { primary: '+5 ပုလင်း', negative: false })
})

test('decimal cost strings round to at most 2 decimals only for display', () => {
  const cardMovement = {
    id: 5,
    product_id: 1,
    type: 'in',
    quantity: '18',
    unit_cost: '833.3333333333',
    conversion_factor: 6,
    entry_conversion: 6,
    purchase_unit_cost: '5000',
    purchase_quantity: 3,
    total_cost: '15000',
    unit: { id: 2, name: 'ကတ်' },
    product: { ...product, purchase_price: '833.3333333333' },
    created_at: '2026-12-29T00:00:00Z',
  }
  assert.deepEqual(movementCostText(cardMovement), {
    primary: '5,000 ကျပ် / ၁ ကတ်',
    secondary: 'အခြေခံ 833.33 ကျပ် / ၁ ပုလင်း',
  })
  assert.deepEqual(movementCostText({ ...cardMovement, purchase_unit_cost: null }), {
    primary: '5,000 ကျပ် / ၁ ကတ်',
    secondary: 'အခြေခံ 833.33 ကျပ် / ၁ ပုလင်း',
  })
  assert.deepEqual(movementCostText({
    ...cardMovement,
    type: 'sale',
    quantity: '-3',
    unit_cost: '833.3333333333',
    unit: null,
  }), { primary: '833.33 ကျပ်' })
  assert.deepEqual(movementQuantityText({
    ...cardMovement,
    type: 'out',
    quantity: '-6',
    purchase_quantity: -1,
  }), { primary: '-1 ကတ်', secondary: '-6 ပုလင်း', negative: true })
  assert.equal(JSON.stringify(movementCostText({
    ...cardMovement,
    unit_cost: null,
    purchase_unit_cost: null,
  })).includes('NaN'), false)
})
