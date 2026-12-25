import { Input } from '@/components/ui/input'
import { Button } from '@/components/ui/button'
import { Search, X } from 'lucide-react'

type Props = {
  search: string
  onSearchChange: (v: string) => void
  placeholder?: string
  children?: React.ReactNode
}

export function ListToolbar({ search, onSearchChange, placeholder = 'ရှာဖွေရန်...', children }: Props) {
  return (
    <div className="flex flex-col gap-3 md:flex-row md:items-center md:justify-between">
      <div className="flex w-full max-w-md items-center gap-2">
        <div className="relative flex-1">
          <Search className="pointer-events-none absolute left-3 top-3 size-4 text-muted-foreground" />
          <Input className="pl-9" value={search} onChange={(e) => onSearchChange(e.target.value)} placeholder={placeholder} />
        </div>
        {search && <Button variant="outline" size="icon" onClick={() => onSearchChange('')}><X className="size-4" /></Button>}
      </div>
      <div className="flex flex-wrap items-center gap-2">{children}</div>
    </div>
  )
}
