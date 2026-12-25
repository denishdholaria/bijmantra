import { ArrowUpRight, Boxes, FlaskConical, Microscope, QrCode, ShieldCheck, Truck } from 'lucide-react'
import { Link } from 'react-router-dom'
import { CommercialInventoryNotice } from '../components/CommercialInventoryNotice'

const actions = [
  { path: 'samples', label: 'Register Sample', icon: FlaskConical },
  { path: 'testing', label: 'Lab Testing', icon: Microscope },
  { path: 'quality-gate', label: 'Quality Gate Scanner', icon: ShieldCheck },
  { path: 'batches', label: 'Processing Batches', icon: Boxes },
  { path: 'dispatch', label: 'Create Dispatch', icon: Truck },
  { path: 'track', label: 'Track Lot', icon: QrCode },
]

export function Dashboard() {
  return (
    <div className="mx-auto max-w-5xl space-y-6 p-4 pb-20 sm:p-6">
      <header className="space-y-1">
        <h1 className="text-2xl font-semibold">Seed Operations</h1>
        <p className="text-sm text-muted-foreground">Commercial seed testing, processing and dispatch</p>
      </header>
      <CommercialInventoryNotice view="dashboard" />
      <nav aria-labelledby="seed-actions" className="space-y-3">
        <h2 id="seed-actions" className="text-lg font-semibold">Quick actions</h2>
        <ul className="grid gap-3 md:grid-cols-2 lg:grid-cols-3">
          {actions.map(({ path, label, icon: Icon }) => (
            <li key={path}>
              <Link to={'/seed-operations/' + path}
                className="flex h-full items-center gap-3 rounded-xl border bg-card p-4 text-sm font-medium text-card-foreground hover:bg-accent">
                <Icon aria-hidden="true" className="h-5 w-5 shrink-0 text-primary" />
                {label}
                <ArrowUpRight aria-hidden="true" className="ml-auto h-4 w-4 shrink-0 text-muted-foreground" />
              </Link>
            </li>
          ))}
        </ul>
      </nav>
    </div>
  )
}

export default Dashboard
