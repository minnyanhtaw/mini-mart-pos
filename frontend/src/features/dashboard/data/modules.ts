import type { LucideIcon } from 'lucide-react'
import { BarChart3, Boxes, ClipboardList, LayoutDashboard, Package, ReceiptText, Settings, ShoppingCart, Tags, UserCog, Users } from 'lucide-react'

export type NavItem = {
  name: string
  url: string
  icon: LucideIcon
  permission?: string
}

export type NavGroup = {
  title: string
  items: NavItem[]
}

export const modules: NavGroup[] = [
  {
    title: 'ရောင်းချမှု',
    items: [
      { name: 'ရောင်းချမည်', url: '/pos', icon: ShoppingCart, permission: 'pos.use' },
      { name: 'ရောင်းအားများ', url: '/sales', icon: ReceiptText, permission: 'sales.manage' },
    ],
  },
  {
    title: 'ဖောက်သည်',
    items: [
      { name: 'ဖောက်သည်များ', url: '/customers', icon: Users, permission: 'customers.manage' },
    ],
  },
  {
    title: 'ကုန်ပစ္စည်း',
    items: [
      { name: 'ပစ္စည်းများ', url: '/products', icon: Package },
      { name: 'အမျိုးအစား', url: '/categories', icon: Tags },
    ],
  },
  {
    title: 'လက်ကျန်စာရင်း',
    items: [
      { name: 'လက်ကျန်စာရင်း', url: '/inventory', icon: Boxes, permission: 'inventory.manage' },
      { name: 'လှုပ်ရှားမှု မှတ်တမ်း', url: '/stock-movements', icon: ClipboardList, permission: 'inventory.manage' },
    ],
  },
  {
    title: 'အစီရင်ခံစာ',
    items: [
      { name: 'အစီရင်ခံစာများ', url: '/reports', icon: BarChart3, permission: 'reports.view' },
    ],
  },
  {
    title: 'စီမံခန့်ခွဲမှု',
    items: [
      { name: 'အသုံးပြုသူများ', url: '/users', icon: UserCog, permission: 'users.manage' },
      { name: 'ဆက်တင်များ', url: '/settings', icon: Settings, permission: 'settings.manage' },
    ],
  },
]

export const dashboardItem: NavItem = {
  name: 'ပင်မစာမျက်နှာ',
  url: '/',
  icon: LayoutDashboard,
}
