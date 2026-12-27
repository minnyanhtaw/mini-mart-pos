import { useState } from 'react'
import { Link } from 'react-router-dom'
import { toast } from 'sonner'
import { Pencil, Plus, Trash2 } from 'lucide-react'
import { api } from '@/lib/api'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { PageBreadcrumb } from '@/components/common/PageBreadcrumb'
import { PageHeader } from '@/components/common/PageHeader'
import { ListToolbar } from '@/components/common/ListToolbar'
import { PaginationBar } from '@/components/common/PaginationBar'
import { ConfirmDialog } from '@/components/common/ConfirmDialog'
import { useUsers, type UserItem } from '../hooks/useUsers'
import { useTableRowKeyboard } from '@/hooks/useTableRowKeyboard'

export function UsersListPage() {
  const { items, loading, search, setSearch, setPage, meta, load } = useUsers()
  const onRowKeyDown = useTableRowKeyboard()
  const [target, setTarget] = useState<UserItem | null>(null)

  const onDelete = async () => {
    if (!target) return
    try { await api.delete(`/users/${target.id}`); toast.success('အသုံးပြုသူ ဖျက်ပြီးပါပြီ'); setTarget(null); void load() }
    catch (err: any) { toast.error(err.response?.data?.message || 'ဖျက်၍မရပါ') }
  }

  return (
    <div className="space-y-5">
      <PageBreadcrumb items={[{ label: 'ပင်မစာမျက်နှာ', to: '/' }, { label: 'အသုံးပြုသူများ' }]} />
      <PageHeader title="အသုံးပြုသူများ" description="ဝန်ထမ်းအကောင့်နှင့် ခွင့်ပြုချက် စီမံပါ" action={<Button asChild><Link to="/users/create"><Plus className="mr-1 size-4" />အသစ်ထည့်မည်</Link></Button>} />
      <Card>
        <CardContent className="space-y-4 pt-6">
          <ListToolbar search={search} onSearchChange={setSearch} placeholder="အမည်/အီးမေးလ်/ဖုန်း ရှာဖွေရန်..." />
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead><tr className="border-b text-left text-muted-foreground">
                <th className="py-2 pr-3">အမည်</th><th className="py-2 pr-3">အီးမေးလ်</th><th className="py-2 pr-3">ဖုန်းနံပါတ်</th><th className="py-2 pr-3">အခြေအနေ</th><th className="py-2 text-right">လုပ်ဆောင်ချက်</th>
              </tr></thead>
              <tbody onKeyDown={onRowKeyDown}>
                {loading && <tr><td className="py-8 text-center text-muted-foreground" colSpan={5}>ခဏစောင့်ပါ...</td></tr>}
                {!loading && items.map((u) => (
                  <tr key={u.id} tabIndex={0} data-row-index data-row-href={`/users/${u.id}/edit`} className="border-b last:border-0 outline-none transition-colors hover:bg-muted/50 focus-visible:ring-2 focus-visible:ring-ring">
                    <td className="py-2 pr-3 font-medium">{u.name}</td>
                    <td className="py-2 pr-3">{u.email}</td>
                    <td className="py-2 pr-3">{u.phone || '-'}</td>
                    <td className="py-2 pr-3">{u.is_active ? 'အသုံးပြု' : 'ပိတ်ထား'}</td>
                    <td className="py-2"><div className="flex justify-end gap-2">
                      <Button size="sm" variant="outline" asChild><Link to={`/users/${u.id}/edit`}><Pencil className="mr-1 size-3.5" />ပြင်မည်</Link></Button>
                      <Button size="sm" variant="destructive" onClick={() => setTarget(u)}><Trash2 className="mr-1 size-3.5" />ဖျက်မည်</Button>
                    </div></td>
                  </tr>
                ))}
                {!loading && items.length === 0 && (
                  <tr><td className="py-12 text-center" colSpan={5}>
                    <div className="space-y-2"><p className="text-muted-foreground">အသုံးပြုသူ မတွေ့ရှိပါ</p><Button asChild size="sm"><Link to="/users/create"><Plus className="mr-1 size-4" />အသုံးပြုသူ အသစ်ထည့်မည်</Link></Button></div>
                  </td></tr>
                )}
              </tbody>
            </table>
          </div>
          <PaginationBar page={meta.current_page} lastPage={meta.last_page} total={meta.total} onPageChange={setPage} />
        </CardContent>
      </Card>
      <ConfirmDialog open={!!target} title="အသုံးပြုသူ ဖျက်မည်" description={`"${target?.name ?? ''}" ကို ဖျက်မှာ သေချာပါသလား။`} destructive onOpenChange={(o) => !o && setTarget(null)} onConfirm={() => void onDelete()} />
    </div>
  )
}
