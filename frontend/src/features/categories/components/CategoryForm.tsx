import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import type { Category } from '../hooks/useCategories'

type Values = { name: string; description: string; is_active: boolean }

export function CategoryForm({ initial, title, submitLabel, loading, onCancel, onSubmit }: { initial?: Partial<Category>; title: string; submitLabel: string; loading?: boolean; onCancel: () => void; onSubmit: (v: Values) => Promise<void> }) {
  const [name, setName] = useState(initial?.name ?? '')
  const [description, setDescription] = useState(initial?.description ?? '')
  const [isActive, setIsActive] = useState(initial?.is_active ?? true)
  const [errors, setErrors] = useState<Record<string, boolean>>({})

  return (
    <Card className="max-w-2xl">
      <CardHeader><CardTitle>{title}</CardTitle></CardHeader>
      <CardContent>
        <form className="space-y-4" onSubmit={(e) => {
          e.preventDefault()
          const next = { name: !name.trim() }
          setErrors(next)
          if (next.name) return
          void onSubmit({ name, description, is_active: isActive })
        }} noValidate>
          <div className="space-y-2">
            <Label required>အမည်</Label>
            <Input value={name} aria-invalid={!!errors.name} onChange={(e) => { setName(e.target.value); setErrors((p) => ({ ...p, name: false })) }} />
            {errors.name && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
          </div>
          <div className="space-y-2"><Label>ဖော်ပြချက်</Label><Input value={description} onChange={(e) => setDescription(e.target.value)} /></div>
          <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={isActive} onChange={(e) => setIsActive(e.target.checked)} />အသုံးပြုမည်</label>
          <div className="flex gap-2">
            <Button type="button" variant="outline" onClick={onCancel} disabled={loading}>မပြုလုပ်တော့ပါ</Button>
            <Button type="submit" disabled={loading}>{loading ? 'သိမ်းနေသည်...' : submitLabel}</Button>
          </div>
        </form>
      </CardContent>
    </Card>
  )
}
