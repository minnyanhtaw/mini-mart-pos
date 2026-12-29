export function formatMmk(value: string | number | null | undefined, maxDecimals = 2): string {
  if (value === null || value === undefined) return '0'
  const text = typeof value === 'string' ? value.trim() : value
  if (text === '') return '0'
  const num = typeof text === 'number' ? text : Number(text)
  if (!Number.isFinite(num)) return '0'
  return num.toLocaleString('en-US', {
    minimumFractionDigits: 0,
    maximumFractionDigits: Math.max(0, maxDecimals),
  })
}

type DecimalParts = {
  negative: boolean
  digits: bigint
  scale: number
}

const ZERO_PARTS: DecimalParts = { negative: false, digits: 0n, scale: 0 }

function parseParts(value: string | number | null | undefined): DecimalParts {
  if (value === null || value === undefined) return ZERO_PARTS
  if (typeof value === 'number' && !Number.isFinite(value)) return ZERO_PARTS
  const text = String(value).trim()
  if (!text) return ZERO_PARTS
  const m = /^([+-]?)(\d+)?(?:\.(\d+))?$/.exec(text)
  if (!m || (!m[2] && !m[3])) return ZERO_PARTS
  const intPart = m[2] || '0'
  const fracPart = m[3] || ''
  const digits = BigInt(intPart + fracPart)
  if (digits === 0n) return ZERO_PARTS
  return { negative: m[1] === '-', digits, scale: fracPart.length }
}

function formatScaled(units: bigint, scale: number): string {
  const negative = units < 0n
  const abs = negative ? -units : units
  const raw = abs.toString().padStart(scale + 1, '0')
  const body = scale === 0
    ? raw
    : (() => {
      const whole = raw.slice(0, raw.length - scale)
      const frac = raw.slice(raw.length - scale).replace(/0+$/, '')
      return frac ? `${whole}.${frac}` : whole
    })()
  return negative ? `-${body}` : body
}

export function multiplyCostByInt(value: string | number | null | undefined, factor: number): string {
  if (!Number.isFinite(factor)) return formatScaled(0n, 0)
  const step = BigInt(Math.trunc(factor))
  const parts = parseParts(value)
  if (step === 0n || parts.digits === 0n) return '0'
  const units = (parts.negative ? -parts.digits : parts.digits) * step
  return formatScaled(units, parts.scale)
}

export function divideCostByInt(value: string | number | null | undefined, factor: number): string {
  const safeFactor = Number.isFinite(factor) ? Math.max(1, Math.trunc(factor)) : 1
  const parts = parseParts(value)
  if (parts.digits === 0n) return '0'
  const costScale = 10
  const numerator = parts.digits * 10n ** BigInt(costScale)
  const denominator = 10n ** BigInt(parts.scale) * BigInt(safeFactor)
  const rounded = (numerator * 2n + denominator) / (denominator * 2n)
  return formatScaled(parts.negative ? -rounded : rounded, costScale)
}
