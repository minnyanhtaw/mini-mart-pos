import { useCallback, type KeyboardEvent } from 'react'
import { useNavigate } from 'react-router-dom'

export function useTableRowKeyboard() {
  const navigate = useNavigate()

  return useCallback((event: KeyboardEvent<HTMLTableSectionElement>) => {
    const row = (event.target as HTMLElement | null)?.closest<HTMLTableRowElement>('tr[data-row-index]')
    if (!row) return
    const body = event.currentTarget
    const rows = Array.from(body.querySelectorAll<HTMLTableRowElement>('tr[data-row-index]'))
    const index = rows.indexOf(row)
    if (index < 0) return

    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      const delta = event.key === 'ArrowDown' ? 1 : -1
      const next = rows[Math.min(rows.length - 1, Math.max(0, index + delta))]
      next?.focus()
    } else if (event.key === 'Escape') {
      event.preventDefault()
      row.blur()
    } else if (event.key === 'Enter' && !event.ctrlKey && !event.metaKey && !event.altKey && !event.shiftKey) {
      const target = event.target as HTMLElement
      if (target !== row) return
      const href = row.dataset.rowHref
      if (href) {
        event.preventDefault()
        navigate(href)
      }
    }
  }, [navigate])
}
