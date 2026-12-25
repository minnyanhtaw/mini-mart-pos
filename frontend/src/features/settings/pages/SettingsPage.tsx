import { useEffect, useState } from 'react'
import { toast } from 'sonner'
import { Monitor, Moon, Sun } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NumberInput } from '@/components/ui/number-input'
import { Label } from '@/components/ui/label'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { api } from '@/lib/api'
import { applyTheme, getTheme, type ThemeMode } from '@/lib/theme'

const themes: { value: ThemeMode; label: string; icon: typeof Sun }[] = [
  { value: 'light', label: 'အလင်း', icon: Sun },
  { value: 'dark', label: 'အမည်း', icon: Moon },
  { value: 'system', label: 'စနစ်အလိုက်', icon: Monitor },
]

export function SettingsPage() {
  const [form, setForm] = useState({
    shop_name: '',
    currency: 'MMK',
    phone: '',
    address: '',
    tax_rate: '0',
    receipt_footer: '',
    allow_negative_stock: false,
  })
  const [error, setError] = useState(false)
  const [saving, setSaving] = useState(false)
  const [theme, setTheme] = useState<ThemeMode>(() => getTheme())

  useEffect(() => {
    api.get('/settings').then((r) => {
      const d = r.data.data || {}
      setForm({
        shop_name: d.shop_name ?? '',
        currency: d.currency ?? 'MMK',
        phone: d.phone ?? '',
        address: d.address ?? '',
        tax_rate: String(d.tax_rate ?? '0'),
        receipt_footer: d.receipt_footer ?? '',
        allow_negative_stock: d.allow_negative_stock === '1' || d.allow_negative_stock === true,
      })
    }).catch(() => undefined)
  }, [])

  const set = (k: string, v: string | boolean) => {
    setForm((f) => ({ ...f, [k]: v }))
    if (k === 'shop_name') setError(false)
  }

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'ဆက်တင်များ' }]} />
      <PageHeader title="ဆက်တင်များ" description="ဆိုင်အချက်အလက်နှင့် စနစ်ဆက်တင်" />
      <Card className="max-w-3xl">
        <CardHeader><CardTitle>ဆိုင်အချက်အလက်</CardTitle></CardHeader>
        <CardContent>
          <form className="space-y-4" onSubmit={(e) => {
            e.preventDefault()
            if (!form.shop_name.trim()) { setError(true); return }
            setSaving(true)
            api.put('/settings', {
              settings: {
                shop_name: form.shop_name.trim(),
                currency: form.currency.trim(),
                phone: form.phone.trim(),
                address: form.address.trim(),
                tax_rate: Number(form.tax_rate || 0),
                receipt_footer: form.receipt_footer.trim(),
                allow_negative_stock: form.allow_negative_stock ? '1' : '0',
              },
            }).then(() => toast.success('ဆက်တင် သိမ်းပြီးပါပြီ'))
              .catch((err: any) => toast.error(err.response?.data?.message || 'သိမ်း၍မရပါ'))
              .finally(() => setSaving(false))
          }} noValidate>
            <div className="space-y-2">
              <Label required>ဆိုင်အမည်</Label>
              <Input value={form.shop_name} aria-invalid={error} onChange={(e) => set('shop_name', e.target.value)} />
              {error && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
            </div>
            <div className="grid gap-4 sm:grid-cols-2">
              <div className="space-y-2"><Label>ငွေကြေး</Label><Input value={form.currency} onChange={(e) => set('currency', e.target.value)} /></div>
              <div className="space-y-2"><Label>အခွန်နှုန်း (%)</Label><NumberInput min="0" value={form.tax_rate} onValueChange={(v) => set('tax_rate', v)} /></div>
              <div className="space-y-2"><Label>ဆိုင်ဖုန်းနံပါတ်</Label><Input value={form.phone} onChange={(e) => set('phone', e.target.value)} /></div>
              <div className="space-y-2"><Label>ဆိုင်လိပ်စာ</Label><Input value={form.address} onChange={(e) => set('address', e.target.value)} /></div>
            </div>
            <div className="space-y-2"><Label>ဘောက်ချာအောက်စာသား</Label><Input value={form.receipt_footer} onChange={(e) => set('receipt_footer', e.target.value)} /></div>
            <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={form.allow_negative_stock} onChange={(e) => set('allow_negative_stock', e.target.checked)} />လက်ကျန်အနုတ်ပြဖွင့်ရန်</label>
            <div className="flex gap-2">
              <Button type="button" variant="outline" onClick={() => void api.get('/settings').then((r) => { const d = r.data.data || {}; setForm({ shop_name: d.shop_name ?? '', currency: d.currency ?? 'MMK', phone: d.phone ?? '', address: d.address ?? '', tax_rate: String(d.tax_rate ?? '0'), receipt_footer: d.receipt_footer ?? '', allow_negative_stock: d.allow_negative_stock === '1' || d.allow_negative_stock === true }) })}>မပြုလုပ်တော့ပါ</Button>
              <Button type="submit" disabled={saving}>{saving ? 'သိမ်းနေသည်...' : 'သိမ်းမည်'}</Button>
            </div>
          </form>
        </CardContent>
      </Card>
      <Card className="max-w-3xl">
        <CardHeader><CardTitle>အသွင်အပြင် (Theme)</CardTitle></CardHeader>
        <CardContent className="space-y-3">
          <p className="text-sm text-muted-foreground">စိတ်ကြိုက် အလင်း/အမည်း အသွင်အပြင် ရွေးချယ်ပါ</p>
          <div className="flex flex-wrap gap-2">
            {themes.map(({ value, label, icon: Icon }) => (
              <Button key={value} type="button" variant={theme === value ? 'default' : 'outline'}
                aria-pressed={theme === value}
                onClick={() => {
                  setTheme(value)
                  applyTheme(value)
                  toast.success('အသွင်အပြင် ပြောင်းလဲပြီးပါပြီ')
                }}>
                <Icon className="mr-2 size-4" />{label}
              </Button>
            ))}
          </div>
        </CardContent>
      </Card>
    </div>
  )
}
