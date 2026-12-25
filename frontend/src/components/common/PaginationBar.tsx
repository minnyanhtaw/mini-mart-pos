import { Button } from '@/components/ui/button'

type Props = {
  page: number
  lastPage: number
  total: number
  onPageChange: (page: number) => void
}

export function PaginationBar({ page, lastPage, total, onPageChange }: Props) {
  if (lastPage <= 1) return <div className="text-xs text-muted-foreground">စုစုပေါင်း {total}</div>
  return (
    <div className="flex items-center justify-between gap-3">
      <div className="text-xs text-muted-foreground">စာမျက်နှာ {page} / {lastPage} (စုစုပေါင်း {total})</div>
      <div className="flex gap-2">
        <Button variant="outline" size="sm" disabled={page <= 1} onClick={() => onPageChange(page - 1)}>နောက်သို့</Button>
        <Button variant="outline" size="sm" disabled={page >= lastPage} onClick={() => onPageChange(page + 1)}>ရှေ့သို့</Button>
      </div>
    </div>
  )
}
