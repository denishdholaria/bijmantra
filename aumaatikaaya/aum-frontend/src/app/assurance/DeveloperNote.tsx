import { Link, useLocation } from 'react-router-dom'
import { createAppRoutes } from '@/app/routing'
import { useSystemStore } from '@/platform/compute/systemStore'
import { cn } from '@/shared/lib/utils'
import { AssuranceDetails, AssuranceTime, RelatedModules, statusBadge } from './AssuranceDetails'
import { readinessPath } from './paths'
import { assuranceRoutePattern } from './routeAssurance'
import { useAssurance } from './useAssurance'

export default function DeveloperNote() {
  const { pathname } = useLocation()
  const sidebarCollapsed = useSystemStore(state => state.sidebarCollapsed)
  const route = assuranceRoutePattern(createAppRoutes(), pathname)
  const manifest = useAssurance()
  const page = manifest.data?.pages.find(record => record.routes.includes(route))
  return (
    <footer className={cn("border-shell bg-shell-chrome text-shell-muted shrink-0 border-t text-xs", sidebarCollapsed && "pl-20")}>
      <details key={route} className="group">
        <summary className="cursor-pointer px-3 py-2 focus-visible:outline focus-visible:outline-2 focus-visible:-outline-offset-2">
          <span className="ml-1 font-semibold text-shell">Developer’s Note</span>
          <span className="ml-2 inline-flex flex-wrap items-center gap-x-2 gap-y-1">
            <span>{page?.name ?? route}</span>
            <span className={statusBadge}>{manifest.isError ? 'Unassessed' : page?.maturity ?? 'Unassessed'}</span>
            <span className={statusBadge}>{manifest.isError ? 'Blocked' : page?.verification ?? 'Not verified'}</span>
            <span>Last verified <AssuranceTime value={manifest.isError ? null : page?.lastVerifiedAt} /></span>
          </span>
          <span className="block pl-4 pt-1">
            {manifest.isError ? 'Assurance records are unavailable.' : page?.summary ??
              (manifest.isPending ? 'Loading the assurance registry…' : 'This page has no assurance record.')}
          </span>
        </summary>
        <div className="max-h-[42vh] space-y-4 overflow-y-auto border-t border-shell px-4 py-3">
          <Link className="font-medium text-shell underline" to={readinessPath}>Readiness dashboard</Link>
          {page && !manifest.isError && <RelatedModules page={page} modules={manifest.data?.modules ?? []} />}
          {page && !manifest.isError && <AssuranceDetails record={page} />}
        </div>
      </details>
    </footer>
  )
}
