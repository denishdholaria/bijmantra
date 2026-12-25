import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { apiClient } from '@/lib/api-client'
import { useAuthStore } from '@/platform/auth/auth'
import { legacyInventoryPage } from '../data/inventory'
import { vaultScope } from '../data/vaultRegistry'

const filters = ['all', 'available', 'low', 'critical', 'expired'] as const

export function SeedInventoryPage() {
  const scope = useAuthStore(vaultScope)
  return scope ? <LegacyRecords key={scope} scope={scope} /> : <p>Sign in to view legacy inventory.</p>
}

function LegacyRecords({ scope }: { scope: string }) {
  const [search, setSearch] = useState('')
  const [filter, setFilter] = useState<typeof filters[number]>('all')
  const inventory = useQuery({
    queryKey: ['seed-bank', 'legacy-inventory', scope, filter],
    queryFn: async ({ signal }) => {
      const records = await apiClient.inventoryService.getLots(filter === 'all' ? undefined : { status: filter }, signal)
      return legacyInventoryPage.parse(records).lots
    },
    retry: false,
  })
  const term = search.trim().toLowerCase()
  const records = inventory.isSuccess ? inventory.data.filter(lot =>
    [lot.lot_id, lot.species, lot.variety].some(value => value?.toLowerCase().includes(term))) : []

  return (
    <section className="mx-auto max-w-6xl space-y-5 p-4 sm:p-6">
      <header className="space-y-2">
        <h1 className="text-2xl font-semibold">Legacy Seed Bank Inventory</h1>
        <p className="text-sm text-muted-foreground">
          These unverified historical records are read-only. Their quantities are excluded from research balances and commercial inventory.
        </p>
      </header>
      <div className="flex flex-wrap gap-3">
        <Input type="search" aria-label="Search legacy inventory" placeholder="Germplasm or lot number"
          value={search} onChange={event => setSearch(event.target.value)} className="sm:w-64" />
        <div className="flex flex-wrap items-center gap-2" role="group" aria-label="Legacy status">
          {filters.map(status => (
            <Button key={status} size="sm" className="capitalize" aria-pressed={status === filter}
              variant={filter === status ? 'default' : 'outline'} onClick={() => setFilter(status)}>
              {status}
            </Button>
          ))}
        </div>
      </div>
      {inventory.isPending ? <p role="status">Loading legacy records…</p>
        : inventory.isError ? (
          <div role="alert" className="space-y-3">
            <p>Legacy inventory unavailable. The records could not be verified.</p>
            <Button variant="outline" onClick={() => void inventory.refetch()}>Retry</Button>
          </div>
        ) : !records.length ? <p>No legacy records match this selection.</p>
          : (
            <div className="overflow-x-auto rounded-lg border">
              <table className="w-full text-left text-sm">
                <caption className="sr-only">Legacy inventory records</caption>
                <thead className="bg-muted">
                  <tr>{['Germplasm', 'Legacy lot', 'Recorded quantity', 'Viability', 'Location', 'Expiry', 'Legacy status']
                    .map(title => <th scope="col" className="p-3" key={title}>{title}</th>)}</tr>
                </thead>
                <tbody>
                  {records.map(lot => (
                    <tr key={lot.lot_id} className="border-t">
                      <td className="p-3">{lot.variety || lot.species || 'Unknown'}</td>
                      <th scope="row" className="p-3 font-mono">{lot.lot_id}</th>
                      <td className="p-3">{lot.quantity == null ? 'Unknown' : lot.quantity + ' ' + (lot.unit || '(unit unknown)')}</td>
                      <td className="p-3">{lot.current_viability == null ? 'Unknown' : lot.current_viability + '%'}</td>
                      <td className="p-3">{lot.storage_location || 'Unknown'}</td>
                      <td className="p-3">{lot.expiry_date || 'Unknown'}</td>
                      <td className="p-3">{lot.status || 'Unknown'}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
    </section>
  )
}
