import { useState } from 'react'
import { Link, useLocation, useSearchParams } from 'react-router-dom'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { z } from 'zod'
import { Button } from '@/components/ui/button'
import { useAuthStore } from '@/platform/auth/auth'
import { vaultRegistry, vaultScope } from '../../data/vaultRegistry'
import { VaultForm } from '../components/VaultForm'

export function VaultManagement() {
  const scope = useAuthStore(vaultScope)
  return scope ? <Registry scope={scope} key={scope} /> : <p>Sign in to view vaults.</p>
}

function Registry({ scope }: { scope: string }) {
  const canWrite = useAuthStore(state => state.user?.permissions?.includes('seedbank:movement:write'))
  const [params] = useSearchParams()
  const { hash } = useLocation()
  const lot = z.string().uuid().safeParse(params.get('lotId'))
  const returnParams = new URLSearchParams(params)
  returnParams.delete('lotId')
  const [adding, setAdding] = useState(false)
  const [saved, setSaved] = useState('')
  const cache = useQueryClient()
  const queryKey = vaultRegistry.key(scope)
  const vaults = useQuery({
    queryKey,
    queryFn: ({ signal }) => vaultRegistry.list(signal),
    retry: false,
  })

  return <section className="mx-auto max-w-5xl space-y-5 p-4 sm:p-6">
    {lot.success && <Link className="text-primary underline" to={{ pathname: '/seed-bank/lots/' + lot.data, search: returnParams.toString(), hash }}>Return to seed lot</Link>}
    <div className="flex flex-wrap items-center justify-between gap-3">
      <h1 className="text-2xl font-semibold">Vault Management</h1>
      {canWrite && !adding && <Button onClick={() => { setSaved(''); setAdding(true) }}>Add Vault</Button>}
    </div>
    <p className="text-sm text-muted-foreground">Register storage locations here. Record counts and transfers on each seed lot.</p>
    {canWrite && adding && <VaultForm scope={scope} onCancel={() => setAdding(false)} onSuccess={name => {
      setAdding(false)
      setSaved(name)
      void cache.invalidateQueries({ queryKey })
    }} />}
    {saved && <p role="status">Registered {saved}.</p>}
    {vaults.isPending && <p role="status">Loading vaults…</p>}
    {vaults.isError && <div role="alert" className="space-y-2">
      <p>Could not load vaults. {vaults.error.message}</p>
      <Button variant="outline" disabled={vaults.isFetching} onClick={() => void vaults.refetch()}>Retry vaults</Button>
    </div>}
    {vaults.isSuccess && vaults.data.length === 0 && <p>No vaults registered in this organization.</p>}
    {vaults.isSuccess && <div className="grid items-start gap-4 md:grid-cols-2">
      {vaults.data.map(({ id, name, location, registration }) =>
        <article key={id} aria-label={name} className="min-w-0 space-y-2 break-words rounded-lg border bg-card p-5 text-card-foreground">
          <h2 className="text-lg font-semibold">{name}</h2>
          <p>{location || 'Location not recorded'}</p>
          <p className="break-all text-xs text-muted-foreground">Vault ID {id}</p>
          {registration && <details className="space-y-2 border-t pt-3 text-sm">
            <summary className="cursor-pointer font-medium">Registration receipt</summary>
            <p>{registration.reason || 'Reason not recorded'}</p>
            <p className="break-all">Registered by {registration.actor_subject} ({registration.actor_issuer})</p>
            <time dateTime={new Date(registration.recorded_at_ms).toISOString()}>
              {new Date(registration.recorded_at_ms).toISOString()}
            </time>
            <p className="break-all text-xs text-muted-foreground">Request ID {registration.request_id}</p>
          </details>}
        </article>)}
    </div>}
  </section>
}

export default VaultManagement
