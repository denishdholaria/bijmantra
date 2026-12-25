import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAuthStore } from '@/platform/auth/auth'
import { platformTransport } from '@/platform/auth/transport'
import { ApiError, ApiErrorType } from '@/shared/lib/api-errors'
import SeedLotCatalog from './SeedLotCatalog'
import RegisterSeedLot from './RegisterSeedLot'

vi.mock('@/platform/auth/auth', async () => {
  const { create } = await import('zustand')
  return { useAuthStore: create(() => ({ authProvider: 'local', user: null })) }
})
vi.mock('@/platform/auth/transport', () => ({
  platformTransport: { get: vi.fn(), post: vi.fn(), getJsonWithHeaders: vi.fn() },
}))

const get = vi.mocked(platformTransport.get)
const history = vi.mocked(platformTransport.getJsonWithHeaders)
const read = 'germplasm:accession:read'
const write = 'germplasm:accession:write'
const stockRead = 'seedbank:movement:read'
const stockWrite = 'seedbank:movement:write'
const user = {
  id: 'custodian', email: 'custodian@example.test', full_name: 'Custodian', is_demo: false,
  is_active: true, is_superuser: false, tenant_id: 'tenant', organization_id: 'org',
  permissions: [read, write, stockRead, stockWrite],
}
const accession = crypto.randomUUID()
const id = crypto.randomUUID()
const mixture = { germplasmDbId: accession, germplasmName: 'Linked material', mixturePercentage: 100 }
const lot = { seedLotDbId: id, seedLotName: 'Preserved label', contentMixture: [mixture] }
const unlinked = { seedLotDbId: crypto.randomUUID(), seedLotName: 'Historic batch' }
const list = (data: Array<typeof lot | typeof unlinked>, totalPages = 1) =>
  ({ result: { data }, metadata: { pagination: { totalPages } } })
const base = '/seed-bank/lots'
const create = '/seed-bank/lots/new'
const detail = base + '/' + id

function open(url = base) {
  const client = new QueryClient({ defaultOptions: { queries: { staleTime: Infinity, retry: false } } })
  render(<QueryClientProvider client={client}><MemoryRouter initialEntries={[url]}>
    <Routes>
      <Route path={base} element={<SeedLotCatalog />} />
      <Route path={base + '/:lotId'} element={<SeedLotCatalog />} />
      <Route path={create} element={<RegisterSeedLot />} />
    </Routes>
  </MemoryRouter></QueryClientProvider>)
  return client
}

beforeEach(() => {
  vi.resetAllMocks()
  useAuthStore.setState({ user })
})

describe('Research Seed Lots', () => {
  it('uses one searchable, paged list and keeps historic lots without inventing a quantity', async () => {
    get.mockResolvedValueOnce(list([lot, unlinked], 2)).mockResolvedValueOnce(list([unlinked], 2))
    open()
    expect(screen.getByRole('status')).toHaveTextContent('Loading registered seed lots')
    await screen.findByText('No accession linked')
    expect(screen.getByRole('heading', { name: 'Research Seed Lots' })).toBeVisible()
    expect(screen.queryByRole('link', { name: /Seed Lot Registry|Back to Seed Lots|New Lot/ })).toBeNull()
    expect(screen.getByRole('link', { name: 'Register seed lot' })).toHaveAttribute('href', create)
    expect(screen.getByRole('link', { name: unlinked.seedLotName })).toHaveAttribute('href', base + '/' + unlinked.seedLotDbId)
    const filter = screen.getByRole('searchbox', { name: /Filter this page/ })
    for (const value of ['PRESERVED', id, 'linked material', accession]) {
      fireEvent.change(filter, { target: { value } })
      expect(screen.getByText(lot.seedLotName)).toBeVisible()
      expect(screen.queryByText(unlinked.seedLotName)).toBeNull()
    }
    fireEvent.change(filter, { target: { value: 'absent' } })
    expect(screen.getByText('No matching lots on this page.')).toBeVisible()
    fireEvent.change(filter, { target: { value: '' } })
    fireEvent.click(screen.getByRole('button', { name: 'Next' }))
    await screen.findByText('Page 2 of 2')
    expect(get).toHaveBeenLastCalledWith('/brapi/v2/seedlots?page=1&pageSize=50', expect.objectContaining({ signal: expect.anything() }))
    expect(screen.getByRole('button', { name: 'Next' })).toBeDisabled()
    fireEvent.click(screen.getByRole('button', { name: 'Previous' }))
    expect(await screen.findByText(lot.seedLotName)).toBeVisible()
  })

  it('keeps the accession in links, then clears it and distinguishes both empty states', async () => {
    get.mockResolvedValueOnce(list([])).mockResolvedValueOnce(list([]))
    const search = '?germplasmDbId=' + accession
    open(base + search)
    await screen.findByText('No registered seed lots linked to this accession.')
    expect(get).toHaveBeenCalledWith('/brapi/v2/seedlots?page=0&pageSize=50&germplasmDbId=' + accession, expect.anything())
    expect(screen.getByRole('link', { name: 'Register seed lot' })).toHaveAttribute('href', create + search)
    fireEvent.click(screen.getByRole('link', { name: 'Show all seed lots' }))
    await screen.findByText('No registered seed lots found.')
    expect(get).toHaveBeenLastCalledWith('/brapi/v2/seedlots?page=0&pageSize=50', expect.anything())
  })

  it('shows a permission denial from the server with no stock, create action or empty result', async () => {
    get.mockRejectedValueOnce(new ApiError('Forbidden', ApiErrorType.FORBIDDEN, 403))
    open()
    expect(await screen.findByRole('alert')).toHaveTextContent(/permission/i)
    expect(screen.queryByRole('link', { name: 'Register seed lot' })).toBeNull()
    expect(screen.queryByText(/No registered seed lots/)).toBeNull()
  })

  it('offers retry on failure and no registration action for an identity reader', async () => {
    useAuthStore.setState({ user: { ...user, permissions: [read] } })
    get.mockRejectedValueOnce(new Error('offline')).mockResolvedValueOnce(list([lot]))
    open()
    expect(await screen.findByRole('alert')).toHaveTextContent(/Could not load/)
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }))
    expect(await screen.findByText(lot.seedLotName)).toBeVisible()
    expect(screen.queryByRole('link', { name: 'Register seed lot' })).toBeNull()
  })

  it.each([{ permissions: [] }, { permissions: [write] }, { permissions: [stockRead, stockWrite] }])(
    'does not disclose records without accession read %o', async ({ permissions }) => {
      useAuthStore.setState({ user: { ...user, permissions } })
      get.mockResolvedValueOnce(list([lot]))
      open()
      expect(await screen.findByRole('alert')).toHaveTextContent(/permission/i)
      expect(get).not.toHaveBeenCalled()
    })

  it.each([{ id: 'other' }, { organization_id: 'org2' }, { tenant_id: 'other' }])(
    'drops the previous identity, balance and action on scope change %o', async change => {
      get.mockResolvedValueOnce({ result: lot }).mockResolvedValueOnce(null).mockResolvedValueOnce([])
      history.mockResolvedValueOnce({
        headers: new Headers({ 'X-Seed-Lot-Read-Id': crypto.randomUUID() }),
        data: { lot_id: id, accession_id: accession, total: '0', unit: 'seed', next_offset: null,
          balances: [{ vault_id: accession, vault_name: 'Cold', quantity: '0' }],
          reconciliation: { movement_count: 1, opening: '0', received: '0', issued: '0', relocated: '0',
            transfer_in: '0', transfer_out: '0', correction_in: '0', correction_out: '0' },
          movements: [{ id: crypto.randomUUID(), lot_id: id, kind: 'opening', quantity: '0', unit: 'seed',
            reason: 'Empty', to_vault_id: accession, stocktake_reference: 'R', stocktake_date: '2026-12-01',
            actor: { issuer: 'local', subject: 'recorder' }, recorded_at_ms: 1797385610000 }] },
      })
      open(detail)
      await screen.findByText('Total stock 0 seed')
      await waitFor(() => expect(get).toHaveBeenCalledTimes(3))
      expect(screen.getByRole('button', { name: 'Save movement' })).toBeDisabled()
      get.mockResolvedValueOnce(new Promise(() => {}))
      act(() => useAuthStore.setState({ user: { ...user, ...change } }))
      expect(screen.queryByText(lot.seedLotName)).toBeNull()
      expect(screen.queryByText('Total stock 0 seed')).toBeNull()
      expect(screen.queryByRole('button', { name: 'Save movement' })).toBeNull()
      expect(screen.getByRole('status')).toHaveTextContent('Loading seed lot')
    })

  it('withdraws registration and cached rows when switching to another organization', async () => {
    get.mockResolvedValueOnce(list([lot])).mockResolvedValueOnce(list([]))
    open()
    await screen.findByText(lot.seedLotName)
    act(() => useAuthStore.setState({ user: { ...user, organization_id: 'org2', permissions: [read] } }))
    expect(screen.queryByText(lot.seedLotName)).toBeNull()
    expect(screen.queryByRole('link', { name: 'Register seed lot' })).toBeNull()
    await screen.findByText('No registered seed lots found.')
  })

  it('shows the original registration but does not request movements with only identity access', async () => {
    useAuthStore.setState({ user: { ...user, permissions: [read] } })
    const request = crypto.randomUUID()
    get.mockResolvedValueOnce({ result: { ...lot, amount: 91, units: 'seed' } }).mockResolvedValueOnce({
      request_id: request, accession_id: accession, lot_id: id, lot_number: lot.seedLotName,
      actor_issuer: 'local', actor_subject: 'recorder', recorded_at_ms: 1797385610000, reason: 'Label checked',
    })
    open(detail)
    await screen.findByText(request)
    expect(screen.getByText('Label checked')).toBeVisible()
    expect(screen.queryByText(/91 seed|Current Stock|Save movement/)).toBeNull()
    expect(history).not.toHaveBeenCalled()
  })

  it.each([{ links: [] }, { links: [mixture, { ...mixture, germplasmDbId: crypto.randomUUID() }] }])(
    'withholds stock entry when there is no unique accession %o', async ({ links }) => {
      get.mockResolvedValueOnce({ result: { ...lot, contentMixture: links } }).mockResolvedValueOnce(null)
      history.mockResolvedValueOnce({ data: { lot_id: id, accession_id: null, unit: null, total: null,
        balances: [], reconciliation: null, movements: [], next_offset: null },
        headers: new Headers({ 'X-Seed-Lot-Read-Id': crypto.randomUUID() }) })
      open(detail)
      await screen.findByText(lot.seedLotName)
      if (!links.length) await screen.findByText('No accession linked')
      expect(screen.queryByRole('button', { name: 'Save movement' })).toBeNull()
    })

  it('refuses to attribute the registration of a different lot to this one', async () => {
    useAuthStore.setState({ user: { ...user, permissions: [read] } })
    get.mockResolvedValueOnce({ result: lot }).mockResolvedValueOnce({
      request_id: crypto.randomUUID(), accession_id: accession, lot_id: crypto.randomUUID(), lot_number: lot.seedLotName,
      actor_issuer: 'local', actor_subject: 'other', recorded_at_ms: 1797385610000, reason: 'Different lot',
    })
    open(detail)
    expect(await screen.findByRole('alert')).toHaveTextContent('Could not load registration history')
    expect(screen.queryByText('Different lot')).toBeNull()
  })

  it('keeps the original request when retrying a mismatched registration receipt', async () => {
    const post = vi.mocked(platformTransport.post)
    get.mockResolvedValueOnce({ id: accession, number: 'ACC', name: null, lifecycle_status: 'active' })
    post.mockResolvedValue({ request_id: crypto.randomUUID(), lot_id: crypto.randomUUID() })
    open(create + '?germplasmDbId=' + accession)
    fireEvent.change(await screen.findByLabelText('Lot number'), { target: { value: 'R-9' } })
    fireEvent.change(screen.getByLabelText('Registration reason'), { target: { value: 'Intake' } })
    const button = screen.getByRole('button', { name: 'Register seed lot' })
    fireEvent.click(button)
    expect(await screen.findByRole('alert')).toHaveTextContent('Registration could not be confirmed')
    expect(screen.getByLabelText('Lot number')).toHaveValue('R-9')
    fireEvent.click(button)
    await waitFor(() => expect(post).toHaveBeenCalledTimes(2))
    expect(post.mock.calls[0][1]).toMatchObject({
      request_id: expect.any(String), accession_id: accession, lot_number: 'R-9', reason: 'Intake',
    })
    expect(post.mock.calls[1]).toEqual(post.mock.calls[0])
  })

  it('refuses a retired accession even from a direct registration URL', async () => {
    get.mockResolvedValueOnce({ id: accession, number: 'ACC', name: null, lifecycle_status: 'retired' })
    open(create + '?germplasmDbId=' + accession)
    expect(await screen.findByRole('alert')).toHaveTextContent('Choose an active accession')
    expect(screen.queryByRole('button', { name: 'Register seed lot' })).toBeNull()
  })
})
