import { useRef, useState, type FormEvent, type RefObject } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Link, useLocation } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { ApiError } from '@/shared/lib/api-errors'
import { useAuthStore } from '@/platform/auth/auth'
import { vaultLabel, vaultRegistry, vaultScope } from '../../../data/vaultRegistry'
import { seedLotCatalog, seedLotListKey } from '../../../data/seedLotCatalog'
import { seedLotMovements, type LotMovements, type MovementInput, type StockUnit } from '../../../data/seedLotMovements'

type MovementChoice = 'receipt' | 'issue' | 'transfer' | 'lot_transfer' | 'add' | 'remove'
const labels = {
  opening: 'Opening stocktake', receipt: 'Receipt', issue: 'Issue', transfer: 'Vault transfer', correction: 'Correction',
  lot_transfer: 'Lot transfer',
}
const selectClass = 'w-full rounded-md border border-input bg-background p-2 text-sm'

export function SeedLotMovements({ lotId, accessionId }: { lotId: string; accessionId?: string }) {
  const permissions = useAuthStore(state => state.user?.permissions)
  const scope = useAuthStore(vaultScope)
  if (!scope || !permissions?.includes('seedbank:movement:read')) return null
  return <Ledger key={scope + lotId} lotId={lotId} scope={scope} accessionId={accessionId}
    writableAccession={permissions.includes('seedbank:movement:write') ? accessionId : undefined} />
}

class UnconfirmedMovement extends Error {
  constructor(readonly requestId: string, cause: unknown) {
    super(cause instanceof Error ? cause.message : 'Unable to verify the response.')
  }
}

type Submission = { input: MovementInput; retryId?: string }

async function submitMovement(scope: string, lotId: string, { input, retryId }: Submission) {
  // Keep the pre-move storage key so an interrupted request can reuse its original UUID.
  const { authProvider, user } = useAuthStore.getState()
  const requestScope = JSON.stringify([authProvider, user?.id, user?.tenant_id ?? user?.organization_id, true])
  const body = new TextEncoder().encode(JSON.stringify([requestScope, lotId, input]))
  const hash = await crypto.subtle.digest('SHA-256', body)
  const key = 'seed-lot-movement:' + Array.from(new Uint8Array(hash), byte => byte.toString(16).padStart(2, '0')).join('')
  const auth = useAuthStore.getState()
  if (vaultScope(auth) !== scope || !auth.user?.permissions?.includes('seedbank:movement:write')) {
    throw new Error('Movement access changed. Reopen this seed lot.')
  }
  let id = retryId ?? crypto.randomUUID()
  try {
    if (!retryId) id = sessionStorage.getItem(key) ?? id
    sessionStorage.setItem(key, id)
  } catch {
    // The active form can retry using the ID on the unconfirmed result.
  }
  try {
    const receipt = await seedLotMovements.record(lotId, id, input)
    try {
      if (sessionStorage.getItem(key) === id) sessionStorage.removeItem(key)
    } catch {
      // The confirmed receipt remains valid when browser storage is unavailable.
    }
    return receipt
  } catch (error) {
    // A rejection on a later retry cannot establish whether the first write committed.
    if (!retryId && error instanceof ApiError && error.statusCode &&
        [400, 401, 403, 404, 409, 422].includes(error.statusCode)) throw error
    throw new UnconfirmedMovement(id, error)
  }
}

function Ledger({ lotId, scope, accessionId, writableAccession }: { lotId: string; scope: string; accessionId?: string; writableAccession?: string }) {
  const { search, hash } = useLocation()
  const [offset, setOffset] = useState(0)
  const queryClient = useQueryClient()
  const queryKey = ['seed-lot-movements', scope, lotId]
  const ledger = useQuery({
    queryKey: [...queryKey, accessionId, offset],
    staleTime: 0,
    gcTime: 0,
    queryFn: ({ signal }) => seedLotMovements.get(lotId, offset, signal, accessionId),
    retry: false,
  })
  const form = useRef<HTMLFormElement>(null)
  const save = useMutation({
    mutationFn: (submission: Submission) => submitMovement(scope, lotId, submission),
    retry: false,
    gcTime: 0,
    onSuccess: async receipt => {
      form.current?.reset()
      setOffset(0)
      await Promise.all([
        queryClient.invalidateQueries({ queryKey }),
        receipt.to_lot_id && queryClient.invalidateQueries({ queryKey: ['seed-lot-movements', scope, receipt.to_lot_id] }),
      ])
    },
  })
  const unconfirmed = save.error instanceof UnconfirmedMovement ? save.error : null
  const locked = save.isPending || !!unconfirmed
  const data = ledger.isError ? undefined : ledger.data
  const names = new Map(data?.balances.map(balance => [balance.vault_id, vaultLabel(balance.vault_name, balance.vault_location)]))
  const vaultName = (id?: string | null) => id ? names.get(id) ?? id : '—'
  return <section aria-label="Stock movements" className="space-y-4 rounded-md border p-4">
    <h2 className="text-lg font-semibold">Stock movements</h2>
    {ledger.isPending && <p role="status">Loading stock movements…</p>}
    {ledger.isError && <div role="alert" className="space-y-2">
      <p>Stock could not be verified. {ledger.error.message}</p>
      <Button variant="outline" type="button" disabled={ledger.isFetching} onClick={() => void ledger.refetch()}>
        Retry stock history
      </Button>
    </div>}
    {unconfirmed && <div role="alert" className="space-y-2 rounded-md border p-3">
      <p className="font-medium">Movement could not be confirmed. {unconfirmed.message}</p>
      <p>The stock may already have changed. Retry the original request or reload and check its ID in the history before entering another movement.</p>
      <p className="break-all text-sm">Request ID <code>{unconfirmed.requestId}</code></p>
      {writableAccession && save.variables && (
        <Button type="button" onClick={() => save.mutate({ input: save.variables.input, retryId: unconfirmed.requestId })}>
          Retry same movement
        </Button>
      )}
    </div>}
    {save.isError && !unconfirmed && <p role="alert">{save.error.message}</p>}
    {save.isSuccess && <p role="status" className="break-all">Movement saved. Receipt <code>{save.data.id}</code></p>}
    {data && <>
      {!locked && <p className="break-all text-xs text-muted-foreground">
        Stock history read receipt <code aria-label="Stock history read receipt">{data.readId}</code>
      </p>}
      {!locked && (data.total === null
        ? <p>Opening stocktake required to establish a balance.</p>
        : <div className="space-y-2">
          <p className="font-medium">Total stock {data.total} {data.unit}</p>
          <dl aria-label="Vault balances" className="grid gap-2 sm:grid-cols-2">
            {data.balances.map(balance => <div key={balance.vault_id}>
              <dt>{vaultName(balance.vault_id)}</dt><dd>{balance.quantity} {data.unit}</dd>
            </div>)}
          </dl>
          {data.reconciliation && <Reconciliation ledger={data} />}
        </div>)}
      {writableAccession && <MovementForm lotId={lotId} accessionId={writableAccession} scope={scope}
        ledger={data} formRef={form} locked={locked} pending={save.isPending}
        onSubmit={input => save.mutate({ input })} />}
      {!locked && data.movements.length > 0 && <div className="overflow-x-auto">
        <table aria-label="Movement history" className="w-full text-left text-sm">
          <thead className="border-b">
            <tr>{['Movement', 'Quantity', 'From', 'To', 'Recorded by'].map(label =>
              <th scope="col" className="p-2" key={label}>{label}</th>)}</tr>
          </thead>
          <tbody>{data.movements.map(movement => <tr key={movement.id} className="border-b">
            <td className="p-2">
              <p>{labels[movement.kind]}</p>
              {movement.to_lot_id && (
                <Link className="text-primary underline break-all"
                  to={{ pathname: '/seed-bank/lots/' + (movement.lot_id === lotId ? movement.to_lot_id : movement.lot_id),
                    search, hash }}>
                  {movement.lot_id === lotId ? 'Destination lot' : 'Source lot'}
                </Link>
              )}
              <p>{movement.reason}</p>
              <p className="break-all text-xs text-muted-foreground">Receipt {movement.id}</p>
              {movement.brapi_batch_id && <p className="break-all">BrAPI batch {movement.brapi_batch_id}</p>}
              {movement.stocktake_reference && <p>{movement.stocktake_reference} · {movement.stocktake_date}</p>}
            </td>
            <td className="p-2">{movement.quantity} {movement.unit}</td>
            <td className="p-2">{vaultName(movement.from_vault_id)}</td>
            <td className="p-2">{vaultName(movement.to_vault_id)}</td>
            <td className="break-all p-2">
              <p>{movement.actor.subject}</p>
              <time dateTime={new Date(movement.recorded_at_ms).toISOString()}>
                {new Date(movement.recorded_at_ms).toLocaleString()}
              </time>
            </td>
          </tr>)}</tbody>
        </table>
      </div>}
      {!locked && (offset > 0 || data.next_offset !== null) && <nav aria-label="Movement pages" className="flex gap-2">
        <Button type="button" variant="outline" disabled={offset === 0} onClick={() => setOffset(Math.max(0, offset - 50))}>
          Newer movements
        </Button>
        <Button type="button" variant="outline" disabled={data.next_offset === null}
          onClick={() => { if (data.next_offset !== null) setOffset(data.next_offset) }}>Older movements</Button>
      </nav>}
    </>}
  </section>
}

function MovementForm({ lotId, accessionId, scope, ledger, formRef, locked, pending, onSubmit }: {
  lotId: string; accessionId: string; scope: string; ledger: LotMovements
  formRef: RefObject<HTMLFormElement | null>; locked: boolean; pending: boolean; onSubmit: (input: MovementInput) => void
}) {
  const { search, hash } = useLocation()
  const vaultParams = new URLSearchParams(search)
  vaultParams.set('lotId', lotId)
  const [choice, setChoice] = useState<MovementChoice>('receipt')
  const vaults = useQuery({
    queryKey: vaultRegistry.key(scope),
    queryFn: ({ signal }) => vaultRegistry.list(signal),
    retry: false,
  })
  const available = vaults.isSuccess ? vaults.data : undefined
  const opening = ledger.unit === null
  const kind = opening ? 'opening' : choice === 'add' || choice === 'remove' ? 'correction' : choice
  const lotTransfer = !opening && choice === 'lot_transfer'
  const needsFrom = lotTransfer || (!opening && (choice === 'issue' || choice === 'transfer' || choice === 'remove'))
  const needsTo = opening || lotTransfer || choice === 'receipt' || choice === 'transfer' || choice === 'add'
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (locked) return
    const form = event.currentTarget
    const fields = new FormData(form)
    const value = (name: string) => String(fields.get(name) ?? '').trim()
    onSubmit({
      kind, quantity: value('quantity'), unit: value('unit') as StockUnit, reason: value('reason'),
      from_vault_id: needsFrom ? value('from') : undefined, to_vault_id: needsTo ? value('to') : undefined,
      to_lot_id: lotTransfer ? value('destination') : undefined,
      stocktake_reference: opening ? value('reference') : undefined, stocktake_date: opening ? value('date') : undefined,
    })
  }

  return <form ref={formRef} className="space-y-3 rounded-md border p-3" onSubmit={submit}>
    <h3 className="font-medium">{opening ? 'Record opening stocktake' : 'Record movement'}</h3>
    <Link className="text-sm text-primary underline" to={{ pathname: '/seed-bank/vault', search: vaultParams.toString(), hash }}>Manage vaults</Link>
    {vaults.isError && <div role="alert">
      <p>Could not load vaults. {vaults.error.message}</p>
      <Button type="button" variant="outline" disabled={vaults.isFetching} onClick={() => void vaults.refetch()}>Retry vaults</Button>
    </div>}
    <fieldset className="grid gap-3 sm:grid-cols-2" disabled={locked || !available?.length}>
      {!opening && <div><Label htmlFor="stock-kind">Movement</Label>
        <select id="stock-kind" value={choice} onChange={event => setChoice(event.target.value as MovementChoice)} className={selectClass}>
          <option value="receipt">Receipt</option><option value="issue">Issue</option><option value="transfer">Vault transfer</option>
          <option value="lot_transfer">Lot transfer</option>
          <option value="add">Correction · Add stock</option><option value="remove">Correction · Remove stock</option>
        </select>
      </div>}
      {lotTransfer && <DestinationLots accessionId={accessionId} lotId={lotId} scope={scope} />}
      {needsFrom && <div><Label htmlFor="stock-from">Source vault</Label>
        <select id="stock-from" name="from" className={selectClass} required>
          <option value="">Select a vault</option>
          {available?.map(vault => <option value={vault.id} key={vault.id}>{vaultLabel(vault.name, vault.location)}</option>)}
        </select>
      </div>}
      {needsTo && <div><Label htmlFor="stock-to">Destination vault</Label>
        <select id="stock-to" name="to" className={selectClass} required>
          <option value="">Select a vault</option>
          {available?.map(vault => <option value={vault.id} key={vault.id}>{vaultLabel(vault.name, vault.location)}</option>)}
        </select>
      </div>}
      <div><Label htmlFor="stock-quantity">Quantity</Label><Input id="stock-quantity" name="quantity" inputMode="decimal" maxLength={32} required /></div>
      <div><Label htmlFor="stock-unit">Unit</Label>
        <select id="stock-unit" name="unit" key={ledger.unit} defaultValue={ledger.unit ?? 'seed'} className={selectClass}>
          {ledger.unit !== 'g' && <option value="seed">Seeds</option>}
          {ledger.unit !== 'seed' && <><option value="g">Grams</option><option value="kg">Kilograms</option></>}
        </select>
      </div>
      {opening && <>
        <div><Label htmlFor="stock-reference">Stocktake reference</Label><Input id="stock-reference" name="reference" maxLength={240} required /></div>
        <div><Label htmlFor="stock-date">Stocktake date</Label><Input id="stock-date" name="date" type="date" required /></div>
      </>}
      <div className="sm:col-span-2"><Label htmlFor="stock-reason">Reason</Label><Input id="stock-reason" name="reason" maxLength={240} required /></div>
    </fieldset>
    {available?.length === 0 && <p>Add a Seed Bank vault before recording stock.</p>}
    {(!locked || pending) && <Button type="submit" disabled={locked || !available?.length}>
      {pending ? 'Saving…' : 'Save movement'}
    </Button>}
  </form>
}

function DestinationLots({ accessionId, lotId, scope }: { accessionId: string; lotId: string; scope: string }) {
  const [page, setPage] = useState(0)
  const lots = useQuery({
    queryKey: seedLotListKey(scope, accessionId, page),
    queryFn: ({ signal }) => seedLotCatalog.list(page, accessionId, signal),
    retry: false,
  })
  const destinations = lots.isSuccess ? lots.data.result.data.filter(lot => lot.seedLotDbId !== lotId &&
    lot.contentMixture?.length === 1 && lot.contentMixture[0].germplasmDbId === accessionId) : undefined
  const totalPages = lots.data?.metadata.pagination.totalPages ?? 0
  return <div className="space-y-2">
    <Label htmlFor="stock-destination">Destination lot</Label>
    <select id="stock-destination" name="destination" className={selectClass} key={page} required>
      <option value="">{lots.isPending ? 'Loading lots…' : 'Select a lot'}</option>
      {destinations?.map(lot => <option value={lot.seedLotDbId} key={lot.seedLotDbId}>{lot.seedLotName}</option>)}
    </select>
    {destinations?.length === 0 && <p>No other lots on this page.</p>}
    {lots.isError && <p role="alert">Could not load destination lots. {lots.error.message}</p>}
    {(page > 0 || totalPages > 1) && <div className="flex items-center gap-2">
      <Button type="button" variant="outline" disabled={page === 0} onClick={() => setPage(page - 1)}>Previous lots</Button>
      <Button type="button" variant="outline" disabled={page + 1 >= totalPages} onClick={() => setPage(page + 1)}>Next lots</Button>
    </div>}
    <p className="text-sm text-muted-foreground">The destination needs an opening stocktake in the same quantity dimension.</p>
  </div>
}

function Reconciliation({ ledger }: { ledger: LotMovements }) {
  const sums = ledger.reconciliation
  if (!sums) return null
  const lines = [
    ['Opening stock', '', sums.opening],
    ['Receipts', '+', sums.received],
    ['Issues', '−', sums.issued],
    ['From other lots', '+', sums.transfer_in],
    ['To other lots', '−', sums.transfer_out],
    ['Corrections added', '+', sums.correction_in],
    ['Corrections removed', '−', sums.correction_out],
  ]
  return <details className="rounded-md border p-3 text-sm">
    <summary className="cursor-pointer font-medium">Reconcile stock · {sums.movement_count} {sums.movement_count === 1 ? 'movement' : 'movements'}</summary>
    <p className="my-2">All recorded movements, including earlier pages. The result matches the sum of the vault balances.</p>
    <table aria-label="Stock reconciliation" className="w-full max-w-lg text-left tabular-nums">
      <thead><tr><th scope="col">Movement</th><th scope="col" className="text-right">Quantity ({ledger.unit})</th></tr></thead>
      <tbody>{lines.map(([label, sign, amount]) => <tr key={label} className="border-t">
        <th scope="row" className="py-1 font-normal">{label}</th>
        <td className="text-right">{sign} {amount}</td>
      </tr>)}</tbody>
      <tfoot><tr className="border-t font-semibold"><th scope="row">Reconciled balance</th>
        <td className="text-right">{ledger.total}</td></tr></tfoot>
    </table>
    <p className="mt-2">{sums.relocated} {ledger.unit} moved between vaults within this lot. These transfers leave the total unchanged.</p>
  </details>
}
