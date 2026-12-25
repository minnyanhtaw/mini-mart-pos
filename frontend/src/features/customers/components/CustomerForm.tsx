import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NumberInput } from '@/components/ui/number-input'
import { Label } from '@/components/ui/label'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import type { Customer } from '../hooks/useCustomers'

type Values = {
  name: string
  opening_balance?: number
}

export function CustomerForm({ initial, title, submitLabel, loading, onCancel, onSubmit }: {
  initial?: Partial<Customer>
  title: string
  submitLabel: string
  loading?: boolean
  onCancel: () => void
  onSubmit: (v: Values) => Promise<void>
}) {
  const [name, setName] = useState(initial?.name ?? '')
  const [openingBalance, setOpeningBalance] = useState('0')
  const [nameError, setNameError] = useState(false)

  return (
    <Card className="max-w-xl">
      <CardHeader><CardTitle>{title}</CardTitle></CardHeader>
      <CardContent>
        <form className="space-y-4" onSubmit={(e) => {
          e.preventDefault()
          if (!name.trim()) { setNameError(true); return }
          void onSubmit({
            name: name.trim(),
            ...(initial ? {} : { opening_balance: Number(openingBalance || 0) }),
          })
        }} noValidate>
          <div className="space-y-2">
            <Label required>ဖောက်သည်အမည်</Label>
            <Input autoFocus value={name} aria-invalid={nameError} onChange={(e) => { setName(e.target.value); setNameError(false) }} />
            {nameError && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
          </div>
          <div className="space-y-2">
            <Label>{initial ? 'အကြွေးကျန်ငွေ' : 'စတင် အကြွေးကျန်ငွေ'}</Label>
            {initial ? (
              <div className="flex h-10 items-center rounded-lg border bg-muted/40 px-3 text-sm font-medium">{Number(initial.outstanding_balance ?? 0).toLocaleString()} ကျပ်</div>
            ) : (
              <NumberInput min="0" value={openingBalance} onValueChange={setOpeningBalance} />
            )}
            <p className="text-xs text-muted-foreground">အကြွေးကျန်ငွေကို ရောင်းချခြင်းနှင့် ဆပ်ငွေမှတ်သားခြင်းဖြင့် အလိုအလျောက် တွက်ပါသည်</p>
          </div>
          <div className="flex gap-2">
            <Button type="button" variant="outline" onClick={onCancel} disabled={loading}>မပြုလုပ်တော့ပါ</Button>
            <Button type="submit" disabled={loading}>{loading ? 'သိမ်းနေသည်...' : submitLabel}</Button>
          </div>
        </form>
      </CardContent>
    </Card>
  )
}
