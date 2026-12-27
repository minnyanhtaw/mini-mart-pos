import { useEffect, useState } from 'react'
import { Navigate, useNavigate } from 'react-router-dom'
import { Eye, EyeOff, Store } from 'lucide-react'
import { toast } from 'sonner'
import { api } from '@/lib/api'
import { getStoredToken, getStoredUser, hasStoredSession, setSession } from '@/lib/auth'
import { recordDiagnostic } from '@/lib/tauri'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'

export function LoginPage() {
  const navigate = useNavigate()
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [showPassword, setShowPassword] = useState(false)
  const [errors, setErrors] = useState<{ email?: string; password?: string }>({})
  const [loading, setLoading] = useState(false)

  const token = getStoredToken()
  const user = getStoredUser()

  useEffect(() => {
    if (!token || !user) document.getElementById('email')?.focus()
  }, [token, user])

  if (hasStoredSession()) return <Navigate to="/" replace />

  const onSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    const next: { email?: string; password?: string } = {}
    if (!email.trim()) next.email = 'အီးမေးလ် လိုအပ်ပါသည်'
    if (!password) next.password = 'စကားဝှက် လိုအပ်ပါသည်'
    setErrors(next)
    if (Object.keys(next).length > 0) return

    setLoading(true)
    try {
      const { data } = await api.post('/login', {
        email: email.trim(),
        password,
        device_name: 'web',
      })
      setSession(data.token, data.user)
      toast.success('အကောင့်ဝင်ရောက်မှု အောင်မြင်ပါသည်')
      navigate('/', { replace: true })
    } catch (err: any) {
      const resp = err.response?.data
      const fieldErrors = resp?.errors
      const detail = err instanceof Error ? err.message : String(err)
      recordDiagnostic('login', 'Login failed', detail.slice(0, 500))
      if (fieldErrors?.email?.[0] || fieldErrors?.password?.[0]) {
        setErrors({
          email: fieldErrors.email?.[0],
          password: fieldErrors.password?.[0],
        })
      }
      toast.error(resp?.message || detail || 'အကောင့်ဝင်ရောက်၍ မရပါ')
    } finally {
      setLoading(false)
    }
  }

  return (
    <main className="min-h-screen bg-background px-4 py-8">
      <div className="mx-auto flex min-h-[calc(100vh-4rem)] w-full max-w-md flex-col justify-center">
        <div className="mb-8 text-center">
          <div className="mx-auto mb-4 flex size-14 items-center justify-center rounded-xl bg-primary text-primary-foreground shadow-sm">
            <Store className="size-7" />
          </div>
          <h1 className="text-2xl font-semibold tracking-tight text-foreground">Mini Mart POS System</h1>
          <p className="mt-2 text-sm text-muted-foreground">အရောင်းနှင့် စာရင်းစီမံခန့်ခွဲမှုစနစ်</p>
        </div>

        <Card className="border-border/80 shadow-sm">
          <CardHeader className="space-y-1">
            <CardTitle className="text-xl">အကောင့်ဝင်ရန်</CardTitle>
            <CardDescription>ဆက်လက်လုပ်ဆောင်ရန် သင့်အချက်အလက်များ ဖြည့်ပါ</CardDescription>
          </CardHeader>
          <CardContent>
            <form className="space-y-4" onSubmit={onSubmit} noValidate>
              <div className="space-y-2">
                <Label htmlFor="email" required>အီးမေးလ်</Label>
                <Input
                  id="email"
                  name="email"
                  type="email"
                  inputMode="email"
                  autoComplete="username"
                  autoCapitalize="none"
                  spellCheck={false}
                  placeholder="name@example.com"
                  value={email}
                  aria-invalid={!!errors.email}
                  aria-describedby={errors.email ? 'email-error' : undefined}
                  disabled={loading}
                  onChange={(e) => {
                    setEmail(e.target.value)
                    if (errors.email) setErrors((p) => ({ ...p, email: undefined }))
                  }}
                />
                {errors.email && <p id="email-error" className="text-xs text-destructive">{errors.email}</p>}
              </div>

              <div className="space-y-2">
                <Label htmlFor="password" required>စကားဝှက်</Label>
                <div className="relative">
                  <Input
                    id="password"
                    name="password"
                    type={showPassword ? 'text' : 'password'}
                    autoComplete="current-password"
                    placeholder="စကားဝှက် ထည့်ပါ"
                    value={password}
                    aria-invalid={!!errors.password}
                    aria-describedby={errors.password ? 'password-error' : undefined}
                    disabled={loading}
                    className="pr-10"
                    onChange={(e) => {
                      setPassword(e.target.value)
                      if (errors.password) setErrors((p) => ({ ...p, password: undefined }))
                    }}
                  />
                  <button
                    type="button"
                    className="absolute inset-y-0 end-0 flex w-10 items-center justify-center text-muted-foreground transition-colors hover:text-foreground disabled:pointer-events-none disabled:opacity-50"
                    onClick={() => setShowPassword((v) => !v)}
                    disabled={loading}
                    aria-label={showPassword ? 'စကားဝှက် ဖျောက်ရန်' : 'စကားဝှက် ပြရန်'}
                    aria-pressed={showPassword}
                  >
                    {showPassword ? <EyeOff className="size-4" /> : <Eye className="size-4" />}
                  </button>
                </div>
                {errors.password && <p id="password-error" className="text-xs text-destructive">{errors.password}</p>}
              </div>

              <Button type="submit" className="w-full" disabled={loading}>
                {loading ? 'ဝင်ရောက်နေသည်...' : 'အကောင့်ဝင်မည်'}
              </Button>
            </form>
          </CardContent>
        </Card>

        <p className="mt-6 text-center text-xs text-muted-foreground">
          ခွင့်ပြုချက်ရှိသော ဝန်ထမ်းများသာ အသုံးပြုနိုင်ပါသည်
        </p>
      </div>
    </main>
  )
}
