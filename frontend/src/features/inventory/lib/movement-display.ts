import type { StockMovement } from '../hooks/useStockMovements'
import { formatMmk, multiplyCostByInt } from '../../../lib/money.ts'

const money = (n: string | number | null | undefined) => `${formatMmk(n)} ကျပ်`

export type MovementQuantityText = { primary: string; secondary?: string; negative: boolean }
export type MovementCostText = { primary: string; secondary?: string }

export function movementQuantityText(m: StockMovement): MovementQuantityText {
  const qty = Number(m.quantity)
  const sign = qty > 0 ? '+' : ''
  const baseUnitName = m.product?.unit?.name ?? ''
  if (m.type !== 'sale' && m.unit?.name && Number(m.entry_conversion ?? 1) > 1) {
    const purchaseQty = Number(m.purchase_quantity ?? qty)
    return {
      primary: `${sign}${purchaseQty.toLocaleString()} ${m.unit.name}`,
      secondary: `${sign}${qty.toLocaleString()}${baseUnitName ? ` ${baseUnitName}` : ''}`,
      negative: qty < 0,
    }
  }
  const unitLabel = m.type !== 'sale' ? (m.unit?.name ?? baseUnitName) : baseUnitName
  return {
    primary: `${sign}${qty.toLocaleString()}${unitLabel ? ` ${unitLabel}` : ''}`,
    negative: qty < 0,
  }
}

export function movementCostText(m: StockMovement): MovementCostText {
  if (m.type === 'sale') {
    return { primary: money(m.unit_cost) }
  }
  const unitLabel = m.unit?.name ?? m.product?.unit?.name ?? ''
  const baseUnitName = m.product?.unit?.name ?? ''
  const entryConversion = Number(m.entry_conversion ?? 1)
  const packCost = m.purchase_unit_cost ?? multiplyCostByInt(m.unit_cost, entryConversion)
  return {
    primary: `${money(packCost)}${unitLabel ? ` / ၁ ${unitLabel}` : ''}`,
    secondary: entryConversion > 1 && baseUnitName ? `အခြေခံ ${money(m.unit_cost)} / ၁ ${baseUnitName}` : undefined,
  }
}
