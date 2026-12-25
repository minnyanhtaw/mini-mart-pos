import { NavLink } from 'react-router-dom'
import { LogOut, PanelLeftClose, PanelLeftOpen, X } from 'lucide-react'
import { dashboardItem, modules } from '../data/modules'
import { getStoredUser } from '@/lib/auth'

type Props = {
  open: boolean
  collapsed: boolean
  onClose: () => void
  onToggleCollapse: () => void
  onLogout: () => void
}

export function Sidebar({ open, collapsed, onClose, onToggleCollapse, onLogout }: Props) {
  const user = getStoredUser()
  const initials = (user?.name || 'U').slice(0, 1).toUpperCase()

  return (
    <>
      {open && <div className="fixed inset-0 z-40 bg-black/60 backdrop-blur-sm lg:hidden" onClick={onClose} />}

      <aside
        className={`fixed inset-y-0 start-0 z-50 flex w-72 flex-col border-e border-border bg-card transition-[width,transform] duration-200 ${
          open ? 'translate-x-0' : '-translate-x-full'
        } lg:translate-x-0 ${collapsed ? 'lg:w-[4.5rem]' : 'lg:w-64'}`}
      >
        <div className="flex items-center justify-between border-b border-border px-4 py-4">
          <div className={`flex flex-col leading-tight ${collapsed ? 'lg:hidden' : ''}`}>
            <p className="text-xl font-bold text-foreground">မီနီမတ်</p>
            <p className="text-xs text-muted-foreground">ကုန်စုံဆိုင် POS စနစ်</p>
          </div>
          {collapsed && <div className="hidden lg:flex w-full justify-center"><span className="text-sm font-bold">MM</span></div>}
          <button type="button" onClick={onClose} aria-label="Close menu" className="p-1.5 text-muted-foreground hover:bg-muted lg:hidden"><X className="size-5" /></button>
          {!collapsed && <button type="button" onClick={onToggleCollapse} aria-label="Collapse menu" className="hidden p-1.5 text-muted-foreground hover:bg-muted lg:block"><PanelLeftClose className="size-5" /></button>}
          {collapsed && <button type="button" onClick={onToggleCollapse} aria-label="Expand menu" className="hidden p-1.5 text-muted-foreground hover:bg-muted lg:block"><PanelLeftOpen className="size-5" /></button>}
        </div>

        <nav className="flex-1 overflow-y-auto px-3 pb-6 pt-4">
          <div className="mb-4">
            <NavLink to={dashboardItem.url} end onClick={onClose} title={dashboardItem.name}
              className={({ isActive }) => `flex items-center gap-3 px-3 py-2.5 text-sm font-medium transition-colors ${isActive ? 'bg-primary text-primary-foreground' : 'text-foreground hover:bg-muted'} ${collapsed ? 'lg:justify-center lg:px-2' : ''}`}>
              <dashboardItem.icon className="size-5 shrink-0" />
              <span className={collapsed ? 'lg:hidden' : ''}>{dashboardItem.name}</span>
            </NavLink>
          </div>

          {modules.map((group) => {
            const items = group.items.filter((item) => !item.permission || user?.permissions?.includes(item.permission))
            if (items.length === 0) return null
            return (
              <div key={group.title} className="mb-5">
                <p className={`mb-1 px-2 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground ${collapsed ? 'lg:hidden' : ''}`}>{group.title}</p>
                <ul className="space-y-1">
                  {items.map((item) => (
                    <li key={item.url}>
                      <NavLink to={item.url} onClick={onClose} title={item.name}
                        className={({ isActive }) => `flex items-center gap-3 px-3 py-2.5 text-sm font-medium transition-colors ${isActive ? 'bg-primary text-primary-foreground' : 'text-foreground hover:bg-muted'} ${collapsed ? 'lg:justify-center lg:px-2' : ''}`}>
                        <item.icon className="size-5 shrink-0" />
                        <span className={collapsed ? 'lg:hidden' : ''}>{item.name}</span>
                      </NavLink>
                    </li>
                  ))}
                </ul>
              </div>
            )
          })}
        </nav>

        <div className="border-t border-border p-3">
          <div className={`flex items-center gap-3 px-2 py-2 ${collapsed ? 'lg:justify-center lg:px-0' : ''}`}>
            <div className="flex size-9 shrink-0 items-center justify-center rounded-full border border-border bg-muted text-sm font-medium">{initials}</div>
            <div className={`min-w-0 ${collapsed ? 'lg:hidden' : ''}`}>
              <p className="truncate text-sm font-medium text-foreground">{user?.name || 'အသုံးပြုသူ'}</p>
              <p className="truncate text-xs text-muted-foreground">{user?.email || ''}</p>
            </div>
          </div>

          <button type="button" onClick={onLogout} className={`mt-1 flex w-full items-center gap-3 px-3 py-2.5 text-sm font-medium text-foreground hover:bg-muted ${collapsed ? 'lg:justify-center lg:px-2' : ''}`} title="ထွက်မည်">
            <LogOut className="size-5 shrink-0" />
            <span className={collapsed ? 'lg:hidden' : ''}>ထွက်မည်</span>
          </button>
        </div>
      </aside>
    </>
  )
}
