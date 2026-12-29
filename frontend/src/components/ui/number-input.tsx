import { useEffect, useRef } from 'react'
import type { ComponentProps } from 'react'
import { cn } from 'cn'

type Props = Omit<ComponentProps<'input'>, 'value' | 'onChange' | 'type'> & {
  value: string
  onValueChange: (value: string) => void
  allowDecimal?: boolean
}

const MYANMAR_DIGITS = '၀၁၂၃၄၅၆၇၈၉'

const toAscii = (raw: string) => raw.replace(/[၀-၉]/g, (d) => String(MYANMAR_DIGITS.indexOf(d)))

const normalize = (raw: string, allowDecimal: boolean) => {
  const cleaned = toAscii(raw).replace(allowDecimal ? /[^\d.]/g : /\D/g, '')
  if (!cleaned) return ''
  const [whole, ...rest] = cleaned.split('.')
  const int = whole.replace(/^0+(?=\d)/, '')
  if (!allowDecimal || rest.length === 0) return int
  return `${int || '0'}.${rest.join('')}`
}

export function NumberInput({ value, onValueChange, onFocus, className, autoFocus, allowDecimal = false, ...props }: Props) {
  const ref = useRef<HTMLInputElement>(null)

  useEffect(() => {
    if (autoFocus) {
      ref.current?.focus()
      ref.current?.select()
    }
  }, [autoFocus])

  return (
    <input
      {...props}
      ref={ref}
      type="text"
      inputMode={allowDecimal ? 'decimal' : 'numeric'}
      data-slot="input"
      data-autofocus={autoFocus ? 'true' : undefined}
      autoFocus={autoFocus}
      value={value}
      onFocus={(e) => { e.currentTarget.select(); onFocus?.(e) }}
      onChange={(e) => onValueChange(normalize(e.target.value, allowDecimal))}
      className={cn(
        'h-10 w-full min-w-0 rounded-lg border border-input bg-transparent px-3 py-2 text-sm transition-colors outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:cursor-not-allowed disabled:bg-input/50 disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 dark:bg-input/30 dark:disabled:bg-input/80 dark:aria-invalid:border-destructive/50 dark:aria-invalid:ring-destructive/40',
        className,
      )}
    />
  )
}
