import { SearchableSelect } from '@/components/ui/searchable-select'

type Option = { value: string; label: string }
export function SortSelect({ value, onChange, options }: { value: string; onChange: (v: string) => void; options: Option[] }) {
  return <SearchableSelect compact className="w-44" value={value} onChange={onChange} options={options} />
}
