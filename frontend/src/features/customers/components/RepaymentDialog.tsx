import { useState } from 'react'
import { toast } from 'sonner'
import { api } from '@/lib/api'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NumberInput } from '@/components/ui/number-input'
import { Label } from '@/components/ui/label'
import { SearchableSelect } from '@/components/ui/searchable-select'
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import type { Customer } from '../hooks/useCustomers'

const money = (n: number | string) => Number(n).toLocaleString() + ' ကျပ်'

export function RepaymentDialog({ customer, open, onOpenChange, onSuccess }: {
  customer: Customer | null
  open: boolean
  onOpenChange: (open: boolean) => void
  onSuccess: () => void
}) {
  const [amount, setAmount] = useState('')
  const [method, setMethod] = useState('cash')
  const [reference, setReference] = useState('')
  const [note, setNote] = useState('')
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState('')

  const balance = Number(customer?.outstanding_balance ?? 0)

  const onSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!customer) return
    const value = Number(amount)
    if (!Number.isInteger(value) || value <= 0 || value > balance) {
      setError(`၁ မှ ${balance.toLocaleString()} အထိ ထည့်ပါ`)
      return
    }
    setError('')
    setSubmitting(true)
    try {
      await api.post(`/customers/${customer.id}/payments`, {
        amount: value,
        method,
        reference: reference.trim() || null,
        note: note.trim() || null,
      })
      toast.success('အကြွေးဆပ်ငွေ မှတ်သားပြီးပါပြီ')
      setAmount('')
      setReference('')
      setNote('')
      onOpenChange(false)
      onSuccess()
    } catch (err: any) {
      toast.error(err.response?.data?.errors?.amount?.[0] || err.response?.data?.message || 'မှတ်သား၍မရပါ')
    } finally { setSubmitting(false) }
  }

  return (
    <Dialog open={open} onOpenChange={(o) => {
      onOpenChange(o)
      if (!o) {
        setError('')
        setAmount('')
        setReference('')
        setNote('')
      }
    }}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>အကြွေးဆပ်ရန်</DialogTitle>
          <DialogDescription>{customer?.name ?? ''} · ကျန်ငွေ {money(balance)}</DialogDescription>
        </DialogHeader>
        <form className="space-y-4" onSubmit={(e) => void onSubmit(e)} noValidate>
          <div className="space-y-2">
            <Label required>ဆပ်ငွေပမာဏ</Label>
            <NumberInput autoFocus min="1" max={balance} value={amount}
              onValueChange={(v) => { setAmount(v); setError('') }} aria-invalid={!!error} />
            {error && <p className="text-xs text-destructive">{error}</p>}
            {balance > 0 && <Button type="button" size="sm" variant="outline" onClick={() => setAmount(String(balance))}>ကျန်ငွေအားလုံး ဆပ်မည်</Button>}
          </div>
          <div className="space-y-2">
            <Label>ငွေပေးချေနည်း</Label>
            <SearchableSelect value={method} onChange={setMethod} options={[{ value: 'cash', label: 'ငွေသား' }, { value: 'card', label: 'ကတ်' }, { value: 'transfer', label: 'လွှဲပြောင်း' }]} />
          </div>
          <div className="space-y-2"><Label>ငွေလွှဲအမှတ် / ကိုးကားချက်</Label><Input value={reference} onChange={(e) => setReference(e.target.value)} /></div>
          <div className="space-y-2"><Label>မှတ်ချက်</Label><Input value={note} onChange={(e) => setNote(e.target.value)} /></div>
          {error && <p className="text-xs text-destructive">{error}</p>}
          <DialogFooter>
            <DialogClose asChild><Button type="button" variant="outline">မလုပ်တော့ပါ</Button></DialogClose>
            <Button type="submit" disabled={submitting || balance <= 0}>{submitting ? 'သိမ်းနေသည်...' : 'ဆပ်ငွေ မှတ်မည်'}</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
