import { useEffect, useState } from 'react'
import { Outlet, useNavigate } from 'react-router-dom'
import { Menu } from 'lucide-react'
import { Sidebar } from './Sidebar'
import { ConfirmDialog } from '@/components/common/ConfirmDialog'
import { clearSession } from '@/lib/auth'
import { api } from '@/lib/api'
import { recordDiagnostic } from '@/lib/tauri'

export function DashboardLayout() {
  const navigate = useNavigate()
  const [open, setOpen] = useState(false)
  const [collapsed, setCollapsed] = useState(false)
  const [logoutOpen, setLogoutOpen] = useState(false)

  useEffect(() => {
    const onResize = () => { if (window.innerWidth >= 1024) setOpen(false) }
    window.addEventListener('resize', onResize)
    return () => window.removeEventListener('resize', onResize)
  }, [])

  const onLogout = async () => {
    setLogoutOpen(false)
    try {
      await api.post('/logout')
    } catch (err) {
      recordDiagnostic('logout', 'Logout API request failed', err instanceof Error ? err.message : String(err))
    }
    clearSession()
    navigate('/login')
  }

  return (
    <div className="min-h-screen bg-background">
      <Sidebar
        open={open}
        collapsed={collapsed}
        onClose={() => setOpen(false)}
        onToggleCollapse={() => setCollapsed((v) => !v)}
        onLogout={() => setLogoutOpen(true)}
      />
      {!open && (
        <button
          type="button"
          onClick={() => setOpen(true)}
          aria-label="Open navigation menu"
          className="fixed start-4 top-4 z-40 bg-card border border-border p-2 text-foreground shadow-sm lg:hidden"
        >
          <Menu className="size-5" />
        </button>
      )}
      <div className={`flex min-h-screen flex-col transition-[padding] duration-200 ${collapsed ? 'lg:ps-[4.5rem]' : 'lg:ps-64'}`}>
        <main className="flex-1 p-4 pt-16 md:p-6 lg:pt-6">
          <Outlet />
        </main>
      </div>
      <ConfirmDialog open={logoutOpen} title="အကောင့်မှ ထွက်မလား?" description="ထွက်ပါက ပြန်လည်ဝင်ရောက်ရန် လိုအပ်ပါသည်။" confirmLabel="ထွက်မည်" destructive onOpenChange={setLogoutOpen} onConfirm={() => void onLogout()} />
    </div>
  )
}
