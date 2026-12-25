import { PackageOpen } from 'lucide-react'
import { Link } from 'react-router-dom'

type InventoryView = 'dashboard' | 'warehouse' | 'alerts'

const views = [
  ['dashboard', 'Seed Operations'],
  ['warehouse', 'Warehouse'],
  ['alerts', 'Stock Alerts'],
] as const

const explanation = {
  dashboard: 'Commercial stock records are not connected. Warehouse balances and stock alerts cannot be reported.',
  warehouse: 'There is no connected source for commercial stock, storage capacity or warehouse usage.',
  alerts: 'Stock alerts require verified commercial balances and thresholds. Alert status is unknown.',
}

// No commercial stock authority is mounted in this deployment.
export function CommercialInventoryNotice({ view }: { view: InventoryView }) {
  return (
    <section aria-labelledby="commercial-inventory" className="flex items-start gap-4 rounded-xl border bg-card p-5 text-card-foreground">
      <PackageOpen aria-hidden="true" className="mt-1 h-6 w-6 shrink-0 text-muted-foreground" />
      <div className="min-w-0 space-y-2">
        <h2 id="commercial-inventory" className="text-base font-semibold">Commercial inventory unavailable</h2>
        <p className="text-sm text-muted-foreground">{explanation[view]}</p>
        <nav aria-label="Commercial inventory" className="flex flex-wrap gap-x-5 gap-y-2 pt-1">
          {views.filter(([route]) => route !== view).map(([route, name]) =>
            <Link key={route} className="text-sm font-medium text-primary underline underline-offset-4"
              to={'/seed-operations/' + route}>{name}</Link>)}
        </nav>
      </div>
    </section>
  )
}
