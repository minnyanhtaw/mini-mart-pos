import { Keyboard } from 'lucide-react'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Button } from '@/components/ui/button'
import type { KeyboardSettings } from '@/lib/keyboard-settings'

const GROUPS = [
  {
    title: 'Barcode scanning',
    rows: [
      ['Scan + Enter / CR / CR+LF', 'Add product or increase quantity'],
      ['F2', 'Focus barcode input'],
      ['Scan without Enter', 'Auto-submits when scanning stops'],
    ],
  },
  {
    title: 'Cart management',
    rows: [
      ['Tab / Shift + Tab', 'Move between fields and cart rows'],
      ['Arrow Up / Arrow Down', 'Select cart row when focused in cart'],
      ['+ / -', 'Increase / decrease selected cart quantity'],
      ['Delete', 'Remove selected cart item'],
      ['F3', 'Focus customer selection'],
      ['F4', 'Toggle retail / wholesale'],
      ['F6', 'Focus discount'],
    ],
  },
  {
    title: 'Checkout and payment',
    rows: [
      ['CHECKOUT_KEY', 'Open checkout / payment'],
      ['Enter', 'Confirm current payment step (never completes a sale)'],
      ['Ctrl + Enter', 'Complete sale when payment is valid'],
      ['Escape', 'Close dialog / cancel'],
    ],
  },
  {
    title: 'Receipt printing',
    rows: [
      ['PRINT_KEY', 'Print / reprint receipt'],
      ['Enter', 'Start a new sale from the receipt screen'],
      ['Print button', 'Print receipt with mouse or click'],
    ],
  },
  {
    title: 'General navigation',
    rows: [
      ['Enter', 'Submit login / safe forms or select focused row'],
      ['Arrow keys + Enter', 'Navigate dropdowns and table rows'],
      ['?', 'Open this shortcut help'],
      ['Escape', 'Close dialogs safely'],
    ],
  },
]

export function KeyboardShortcutsDialog({
  open,
  onOpenChange,
  settings,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  settings: KeyboardSettings
}) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2"><Keyboard className="size-4" />Keyboard shortcuts</DialogTitle>
          <DialogDescription>Keyboard-first POS workflow. Checkout: {settings.checkoutShortcut} · Print receipt: {settings.printShortcut} · Barcode auto-submit: on</DialogDescription>
        </DialogHeader>
        <div className="grid gap-4 sm:grid-cols-2">
          {GROUPS.map((group) => (
            <div key={group.title} className="space-y-1.5">
              <h3 className="text-sm font-semibold">{group.title}</h3>
              <div className="divide-y rounded-md border">
                {group.rows.map(([key, label]) => {
                  const displayKey = key === 'CHECKOUT_KEY'
                    ? `${settings.checkoutShortcut} (configurable)`
                    : key === 'PRINT_KEY'
                      ? `${settings.printShortcut} (configurable)`
                      : key
                  return (
                    <div key={key} className="flex items-center justify-between gap-2 px-2 py-1.5 text-xs">
                      <kbd className="rounded border bg-muted px-1.5 py-0.5 font-mono text-[11px]">{displayKey}</kbd>
                      <span className="text-end text-muted-foreground">{label}</span>
                    </div>
                  )
                })}
              </div>
            </div>
          ))}
        </div>
        <div className="flex justify-end">
          <Button type="button" variant="outline" data-autofocus="true" onClick={() => onOpenChange(false)}>Close (Esc)</Button>
        </div>
      </DialogContent>
    </Dialog>
  )
}
