import { ChevronDown, ChevronUp, ChevronsUpDown } from 'lucide-react'

type Props = {
  label: string
  column: string
  sort: string
  dir: 'asc' | 'desc'
  onSort: (column: string) => void
  className?: string
}

export function SortableHead({ label, column, sort, dir, onSort, className = '' }: Props) {
  const active = sort === column
  const Icon = active ? (dir === 'asc' ? ChevronUp : ChevronDown) : ChevronsUpDown
  return (
    <th className={`py-2 pr-3 ${className}`}>
      <button type="button" onClick={() => onSort(column)} className="inline-flex items-center gap-1 hover:text-foreground">
        <span>{label}</span>
        <Icon className={`size-3.5 ${active ? 'text-foreground' : 'text-muted-foreground/60'}`} />
      </button>
    </th>
  )
}
