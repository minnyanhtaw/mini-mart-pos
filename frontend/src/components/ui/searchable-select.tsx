import { useEffect, useMemo, useRef, useState } from 'react'
import { Check, ChevronDown, Plus, Trash2 } from 'lucide-react'
import { Popover } from 'radix-ui'
import { cn } from 'cn'
import { Input } from '@/components/ui/input'

export type SelectOption = { value: string; label: string; match?: string }

type Props = {
  value: string
  onChange: (value: string) => void
  options: SelectOption[]
  placeholder?: string
  searchPlaceholder?: string
  emptyLabel?: string
  className?: string
  invalid?: boolean
  disabled?: boolean
  autoFocus?: boolean
  compact?: boolean
  allowCreate?: boolean
  onDelete?: (value: string) => Promise<void> | void
  searchThreshold?: number
  searchable?: boolean
}

export function SearchableSelect({
  value, onChange, options, placeholder = 'ရွေးချယ်ပါ', searchPlaceholder = 'ရှာဖွေရန်...',
  emptyLabel = 'မတွေ့ရှိပါ', className, invalid, disabled, autoFocus, compact, allowCreate, onDelete,
  searchThreshold = 8, searchable,
}: Props) {
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  const [active, setActive] = useState(0)
  const listRef = useRef<HTMLDivElement>(null)
  const searchEnabled = searchable ?? options.length >= searchThreshold

  const createOption = useMemo(() => {
    const q = query.trim()
    if (!searchEnabled || !allowCreate || !q || options.some((o) => (o.match ?? o.label).toLowerCase() === q.toLowerCase())) return null
    return { value: `new:${q}`, label: q }
  }, [options, query, allowCreate, searchEnabled])

  const filtered = useMemo(() => {
    const q = searchEnabled ? query.trim().toLowerCase() : ''
    return q ? options.filter((o) => o.label.toLowerCase().includes(q) || (o.match ?? '').toLowerCase().includes(q)) : options
  }, [options, query, searchEnabled])

  useEffect(() => {
    if (open) { setQuery(''); setActive(0) }
  }, [open, searchEnabled])

  useEffect(() => {
    if (open) listRef.current?.children[active]?.scrollIntoView({ block: 'nearest' })
  }, [active, open])

  const selected = options.find((o) => o.value === value)

  const choose = (next: string) => {
    onChange(next)
    setOpen(false)
  }

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button
          type="button"
          autoFocus={autoFocus}
          data-autofocus={autoFocus ? 'true' : undefined}
          disabled={disabled}
          aria-invalid={invalid}
          onKeyDown={(e) => {
            if (!open && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
              e.preventDefault()
              setActive(e.key === 'ArrowUp' ? Math.max(0, options.length - 1) : 0)
              setOpen(true)
            }
          }}
          className={cn(
            'flex w-full items-center justify-between gap-2 rounded-md border bg-background px-3 text-start text-sm outline-none transition-colors focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:opacity-50',
            compact ? 'h-9' : 'h-10',
            invalid ? 'border-destructive' : 'border-input',
            className,
          )}
        >
          <span className={cn('truncate', !value && 'text-muted-foreground')}>{value ? (selected?.label ?? placeholder) : placeholder}</span>
          <ChevronDown className="size-4 shrink-0 text-muted-foreground" />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          align="start"
          sideOffset={4}
          className="z-50 w-[var(--radix-popover-trigger-width)] rounded-md border bg-popover p-1 text-popover-foreground shadow-md outline-none"
        >
          {searchEnabled && (
            <div className="p-1">
              <Input
                autoFocus
                value={query}
                onChange={(e) => { setQuery(e.target.value); setActive(0) }}
                placeholder={searchPlaceholder}
                onKeyDown={(e) => {
                  if (e.key === 'ArrowDown') { e.preventDefault(); setActive((i) => Math.min(i + 1, filtered.length - 1)) }
                  else if (e.key === 'ArrowUp') { e.preventDefault(); setActive((i) => Math.max(i - 1, 0)) }
                  else if (e.key === 'Escape') { e.preventDefault(); setOpen(false) }
                  else if (e.key === 'Enter') { e.preventDefault(); if (filtered[active]) choose(filtered[active].value); else if (createOption) choose(createOption.value) }
                }}
              />
            </div>
          )}
          <div ref={listRef} tabIndex={searchEnabled ? undefined : 0} className="max-h-60 overflow-y-auto outline-none" onKeyDown={(e) => {
            if (searchEnabled) return
            if (e.key === 'ArrowDown') { e.preventDefault(); setActive((i) => Math.min(i + 1, filtered.length - 1)) }
            else if (e.key === 'ArrowUp') { e.preventDefault(); setActive((i) => Math.max(i - 1, 0)) }
            else if (e.key === 'Escape') { e.preventDefault(); setOpen(false) }
            else if (e.key === 'Enter') { e.preventDefault(); if (filtered[active]) choose(filtered[active].value) }
          }}>
            {filtered.map((o, i) => (
              <button
                key={o.value}
                type="button"
                onClick={() => choose(o.value)}
                onMouseEnter={() => setActive(i)}
                className={cn(
                  'flex w-full items-center justify-between gap-2 rounded-sm px-2 py-1.5 text-start text-sm',
                  i === active ? 'bg-accent text-accent-foreground' : 'hover:bg-muted',
                )}
              >
                <span className="truncate">{o.label}</span>
                <span className="flex shrink-0 items-center gap-1">
                  {o.value === value && <Check className="size-3.5" />}
                  {onDelete && o.value && !o.value.startsWith('new:') && (
                    <span
                      title="ဖျက်ရန်"
                      onClick={(e) => { e.stopPropagation(); void onDelete(o.value) }}
                      className="rounded p-0.5 text-muted-foreground hover:bg-destructive/10 hover:text-destructive"
                    >
                      <Trash2 className="size-3.5" />
                    </span>
                  )}
                </span>
              </button>
            ))}
            {filtered.length === 0 && !createOption && <p className="px-2 py-4 text-center text-xs text-muted-foreground">{emptyLabel}</p>}
            {createOption && (
              <button
                type="button"
                onClick={() => choose(createOption.value)}
                className="flex w-full items-center gap-2 rounded-sm border-t px-2 py-2 text-start text-sm text-primary hover:bg-primary/5"
              >
                <Plus className="size-3.5 shrink-0" />
                <span className="truncate">"{createOption.label}" အသစ်ဖန်တီးမည်</span>
              </button>
            )}
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}
