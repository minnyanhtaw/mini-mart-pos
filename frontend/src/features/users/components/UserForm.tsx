import { useEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { api } from '@/lib/api'
import type { PermissionItem, UserItem } from '../hooks/useUsers'

type Values = {
  name: string
  email: string
  phone: string | null
  password?: string
  is_active: boolean
  permission_ids: number[]
}

export function UserForm({ initial, title, submitLabel, loading, onCancel, onSubmit }: {
  initial?: Partial<UserItem>
  title: string
  submitLabel: string
  loading?: boolean
  onCancel: () => void
  onSubmit: (v: Values) => Promise<void>
}) {
  const [permissions, setPermissions] = useState<PermissionItem[]>([])
  const [form, setForm] = useState({
    name: initial?.name ?? '',
    email: initial?.email ?? '',
    phone: initial?.phone ?? '',
    password: '',
    is_active: initial?.is_active ?? true,
    permission_ids: (initial?.permissions ?? []).map((p) => String(p.id)),
  })
  const [errors, setErrors] = useState<Record<string, boolean>>({})

  useEffect(() => { api.get('/users/permissions').then((r) => setPermissions(r.data.data || r.data || [])).catch(() => undefined) }, [])

  const set = (k: string, v: any) => {
    setForm((f) => ({ ...f, [k]: v }))
    setErrors((p) => ({ ...p, [k]: false }))
  }

  const togglePermission = (id: string) => {
    set('permission_ids', form.permission_ids.includes(id) ? form.permission_ids.filter((x) => x !== id) : [...form.permission_ids, id])
  }

  const groups = [...new Set(permissions.map((p) => p.group))]

  return (
    <Card className="max-w-3xl">
      <CardHeader><CardTitle>{title}</CardTitle></CardHeader>
      <CardContent>
        <form className="space-y-4" onSubmit={(e) => {
          e.preventDefault()
          const next = {
            name: !form.name.trim(),
            email: !form.email.trim(),
            password: !initial?.id && !form.password,
          }
          setErrors(next)
          if (Object.values(next).some(Boolean)) return
          void onSubmit({
            name: form.name.trim(),
            email: form.email.trim(),
            phone: form.phone.trim() || null,
            ...(form.password ? { password: form.password } : {}),
            is_active: form.is_active,
            permission_ids: form.permission_ids.map(Number),
          })
        }} noValidate>
          <div className="grid gap-4 sm:grid-cols-2">
            <div className="space-y-2">
              <Label required>အမည်</Label>
              <Input value={form.name} aria-invalid={!!errors.name} onChange={(e) => set('name', e.target.value)} />
              {errors.name && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
            </div>
            <div className="space-y-2">
              <Label required>အီးမေးလ်</Label>
              <Input type="email" value={form.email} aria-invalid={!!errors.email} onChange={(e) => set('email', e.target.value)} />
              {errors.email && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
            </div>
          </div>
          <div className="grid gap-4 sm:grid-cols-2">
            <div className="space-y-2"><Label>ဖုန်းနံပါတ်</Label><Input value={form.phone} onChange={(e) => set('phone', e.target.value)} /></div>
            <div className="space-y-2">
              <Label required={!initial?.id}>စကားဝှက်</Label>
              <Input type="password" value={form.password} aria-invalid={!!errors.password} placeholder={initial?.id ? 'ပြောင်းလဲလိုပါက ထည့်ပါ' : ''} onChange={(e) => set('password', e.target.value)} />
              {errors.password && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
            </div>
          </div>
          <div className="space-y-3">
            <Label>ခွင့်ပြုချက်များ</Label>
            <div className="space-y-2 rounded-md border p-3">
              {groups.map((group) => (
                <div key={group} className="space-y-1">
                  <p className="text-xs font-medium text-muted-foreground">{group}</p>
                  <div className="flex flex-wrap gap-4">
                    {permissions.filter((p) => p.group === group).map((p) => (
                      <label key={p.id} className="flex items-center gap-2 text-sm">
                        <input type="checkbox" checked={form.permission_ids.includes(String(p.id))} onChange={() => togglePermission(String(p.id))} />
                        {p.name}
                      </label>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          </div>
          <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={form.is_active} onChange={(e) => set('is_active', e.target.checked)} />အသုံးပြုမည်</label>
          <div className="flex gap-2">
            <Button type="button" variant="outline" onClick={onCancel} disabled={loading}>မပြုလုပ်တော့ပါ</Button>
            <Button type="submit" disabled={loading}>{loading ? 'သိမ်းနေသည်...' : submitLabel}</Button>
          </div>
        </form>
      </CardContent>
    </Card>
  )
}
