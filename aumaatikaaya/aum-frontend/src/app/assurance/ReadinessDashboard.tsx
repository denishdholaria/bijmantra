import { useEffect } from 'react'
import { Link, useLocation } from 'react-router-dom'
import { createAppRoutes } from '@/app/routing'
import { flattenRoutePaths } from '@/app/routing/routeTree'
import type { Maturity, ModuleView } from '../../../scripts/assurance/schema'
import { AssuranceDetails, AssuranceTime, RelatedModules, statusBadge } from './AssuranceDetails'
import { readinessPath } from './paths'
import { useAssurance } from './useAssurance'

const stages: Maturity[] = ['Unassessed', 'Preview', 'Alpha', 'Beta', 'Production-ready']

export default function ReadinessDashboard() {
  const { data, isError, refetch, isFetching } = useAssurance()
  const { hash } = useLocation()
  const loaded = Boolean(data)
  useEffect(() => {
    if (!loaded || !hash) return
    const target = document.getElementById(hash.slice(1))
    if (target instanceof HTMLDetailsElement) {
      target.open = true
      target.scrollIntoView({ block: 'nearest' })
    }
  }, [loaded, hash])

  const mapped = new Set(data?.pages.flatMap(page => page.routes))
  const routePatterns = [...flattenRoutePaths(createAppRoutes())]
    .filter(path => !path.includes('*') && ![readinessPath, '/', '/gateway', '/login', '/auth/callback'].includes(path))
  const unmapped = routePatterns.filter(path => !mapped.has(path)).sort()
  const inactive = [...mapped].filter(path => !routePatterns.includes(path))
  const pages = data?.pages.filter(page => page.routes.some(path => routePatterns.includes(path))) ?? []
  const packs = new Map<string, ModuleView[]>()
  for (const module of data?.modules ?? []) {
    const list = packs.get(module.pack) ?? []
    list.push(module)
    packs.set(module.pack, list)
  }
  const counts = data ? [
    ['Registered implemented modules', data.modules.length],
    ...stages.map(stage => [stage, data.modules.filter(module => module.maturity === stage).length]),
    ['Stale verification', data.modules.filter(module => module.verification === 'Stale').length],
    ['Failed or blocked verification', data.modules.filter(module => ['Failed', 'Blocked'].includes(module.verification)).length],
    ['Open critical issues', data.modules.filter(module => module.defects.some(defect => defect.severity === 'critical')).length],
  ] : []

  return (
    <main className="mx-auto max-w-5xl space-y-6 p-4 text-shell sm:p-6">
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div className="space-y-1">
          <h1 className="text-2xl font-semibold">Module readiness</h1>
          <p className="text-sm text-shell-muted">Engineering assessments for registered implementations and active page routes.</p>
        </div>
        <button className="rounded-md border border-shell px-3 py-1.5 text-sm" onClick={() => void refetch()} disabled={isFetching} type="button">
          {isFetching ? 'Checking…' : 'Refresh evidence'}
        </button>
      </header>
      {isError && <p role="alert">Assurance records are unavailable. See the local Vite log.</p>}
      {data && !isError && <>
        <dl className="grid grid-cols-2 gap-2 sm:grid-cols-3">
          {counts.map(([label, count]) => (
            <div key={label} className="rounded-md border border-shell bg-shell-panel p-3">
              <dt className="text-sm text-shell-muted">{label}</dt>
              <dd className="mt-1 text-xl font-semibold">{count}</dd>
            </div>
          ))}
        </dl>
        <section className="space-y-3" aria-labelledby="assurance-modules">
          <h2 id="assurance-modules" className="text-lg font-semibold">Modules by capability pack</h2>
          {[...packs.values()].map(modules => (
            <section key={modules[0].pack} className="space-y-2">
              <h3 className="text-sm font-medium">{modules[0].packName}</h3>
              {modules.map(module => (
                <details className="rounded-md border border-shell p-3 text-sm" id={module.id} key={module.id}>
                  <summary className="cursor-pointer space-x-2">
                    <strong>{module.name}</strong>
                    <span className={statusBadge}>{module.maturity}</span>
                    <span>{module.verification}</span>
                  </summary>
                  <p className="mt-3 text-shell-muted"><code>{module.id}</code> · Catalog lifecycle {module.lifecycle}</p>
                  <p className="mb-3 text-shell-muted">{module.summary} Last verified <AssuranceTime value={module.lastVerifiedAt} /></p>
                  <AssuranceDetails record={module} />
                </details>
              ))}
            </section>
          ))}
        </section>
        <section className="space-y-3" aria-labelledby="assurance-pages">
          <h2 id="assurance-pages" className="text-lg font-semibold">Pages by readiness</h2>
          {stages.filter(stage => pages.some(page => page.maturity === stage) || (stage === 'Unassessed' && unmapped.length))
            .map(stage => (
              <section key={stage} className="space-y-2">
                <h3 className="text-sm font-medium">{stage}</h3>
                {pages.filter(page => page.maturity === stage).map(page => (
                  <details className="space-y-3 rounded-md border border-shell p-3 text-sm" key={page.id}>
                    <summary className="cursor-pointer space-x-2"><strong>{page.name}</strong><span>{page.verification}</span></summary>
                    <ul>{page.routes.map(route => <li key={route}>
                      {/[:*]/.test(route) || inactive.includes(route) ? <code>{route}</code> : <Link className="underline" to={route}>{route}</Link>}
                    </li>)}</ul>
                    <RelatedModules page={page} modules={data.modules} />
                    <AssuranceDetails record={page} />
                  </details>
                ))}
                {stage === 'Unassessed' && unmapped.length > 0 && (
                  <details className="rounded-md border border-shell p-3 text-sm">
                    <summary className="cursor-pointer">{unmapped.length} unmapped route patterns</summary>
                    <ul className="mt-3 grid gap-1 sm:grid-cols-2">{unmapped.map(route => <li key={route}><code>{route}</code></li>)}</ul>
                  </details>
                )}
              </section>
            ))}
          {inactive.length > 0 && <p className="text-sm text-shell-muted">Mapped routes inactive in this session · {inactive.join(', ')}</p>}
        </section>
      </>}
    </main>
  )
}
