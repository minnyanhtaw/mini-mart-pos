import { useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { toast } from 'sonner'
import { api } from '@/lib/api'
import { setSession } from '@/lib/auth'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'

export function LoginPage() {
  const navigate = useNavigate()
  const [email, setEmail] = useState('admin@minimart.local')
  const [password, setPassword] = useState('password')
  const [errors, setErrors] = useState<Record<string, boolean>>({})
  const [loading, setLoading] = useState(false)

  const onSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    const next = { email: !email.trim(), password: !password.trim() }
    setErrors(next)
    if (next.email || next.password) return
    setLoading(true)
    try {
      const { data } = await api.post('/login', { email, password, device_name: 'web' })
      setSession(data.token, data.user)
      toast.success('အကောင့်ဝင်ရောက်မှု အောင်မြင်ပါသည်')
      navigate('/')
    } catch (err: any) {
      toast.error(err.response?.data?.message || 'အကောင့်ဝင်ရောက်၍ မရပါ')
    } finally {
      setLoading(false)
    }
  }

  return (
    <main className="min-h-screen flex items-center justify-center p-4 bg-background">
      <Card className="w-full max-w-md">
        <CardHeader>
          <CardTitle>မီနီမတ် POS</CardTitle>
          <CardDescription>ဆက်လက်လုပ်ဆောင်ရန် အကောင့်ဝင်ပါ</CardDescription>
        </CardHeader>
        <CardContent>
          <form className="space-y-4" onSubmit={onSubmit} noValidate>
            <div className="space-y-2">
              <Label htmlFor="email" required>အီးမေးလ်</Label>
              <Input id="email" type="email" value={email} aria-invalid={!!errors.email} onChange={(e) => { setEmail(e.target.value); setErrors((p) => ({ ...p, email: false })) }} />
              {errors.email && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
            </div>
            <div className="space-y-2">
              <Label htmlFor="password" required>စကားဝှက်</Label>
              <Input id="password" type="password" value={password} aria-invalid={!!errors.password} onChange={(e) => { setPassword(e.target.value); setErrors((p) => ({ ...p, password: false })) }} />
              {errors.password && <p className="text-xs text-destructive">လိုအပ်သည်</p>}
            </div>
            <Button className="w-full" disabled={loading}>{loading ? 'ဝင်နေသည်...' : 'ဝင်မည်'}</Button>
          </form>
        </CardContent>
      </Card>
    </main>
  )
}
