import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { createMemoryRouter, RouterProvider } from 'react-router-dom'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { platformTransport } from '@/platform/auth/transport'
import { seedOperationsRoutes } from '@/capabilities/seed-operations/routes'
import { seedBankRoutes } from '@/capabilities/seed-bank/routes'

const auth = vi.hoisted(() => ({
  authProvider: 'local', isAuthenticated: true, isAuthInitialized: true, isExternalAuthEnabled: () => false,
  user: { id: 'one', organization_id: 'org', permissions: ['germplasm:accession:read'] },
}))
vi.mock('@/platform/auth/auth', () => ({
  useAuthHydrated: () => true,
  useAuthStore: Object.assign((select: (state: typeof auth) => unknown) => select(auth), { getState: () => auth }),
}))
vi.mock('@/components/Layout', () => ({ Layout: ({ children }: { children: React.ReactNode }) => children }))
vi.mock('@/platform/auth/transport', () => ({
  platformTransport: { get: vi.fn(), post: vi.fn(), put: vi.fn(), delete: vi.fn(), getJsonWithHeaders: vi.fn() },
}))

const lots = '/seed-bank/lots'
const id = crypto.randomUUID()
const accession = crypto.randomUUID()
const suffix = '?germplasmDbId=' + accession + '&from=a%2Bb%20c&from=d#stock'
const lot = { seedLotDbId: id, seedLotName: 'Physical lot', amount: 27, units: 'seed',
  contentMixture: [{ germplasmDbId: accession, germplasmName: 'Accession name', mixturePercentage: 100 }] }
const get = vi.mocked(platformTransport.get)

function open(path: string) {
  const router = createMemoryRouter([...seedBankRoutes, ...seedOperationsRoutes,
    { path: '/login', element: <p>Sign in</p> },
  ], { initialEntries: [path] })
  const changes: string[] = []
  router.subscribe(({ historyAction, location }) => {
    changes.push(historyAction + ' ' + location.pathname + location.search + location.hash)
  })
  render(<QueryClientProvider client={new QueryClient()}><RouterProvider router={router} /></QueryClientProvider>)
  return { router, changes }
}

beforeEach(() => {
  vi.resetAllMocks()
  auth.isAuthenticated = true
  auth.user.permissions = ['germplasm:accession:read']
  get.mockImplementation(async url => {
    if (url.startsWith('/brapi/v2/seedlots?')) return { result: { data: [lot] }, metadata: { pagination: { totalPages: 1 } } }
    if (url.startsWith('/brapi/v2/seedlots/')) return { result: lot }
    if (url.endsWith('/registration')) return null
    if (url === '/api/v2/seed-bank/vaults') return []
    throw new Error('Unexpected request ' + url)
  })
})

describe('protected research lot bookmarks', () => {
  it.each([
    ['/seedlots', lots],
    ['/seedlots/registry', lots],
    ['/seed-operations/lots', lots],
    ['/seedlots/new', lots + '/new'],
    ['/seedlots/registry/' + id, lots + '/' + id],
    ['/seedlots/' + id, lots + '/' + id],
    ['/seedlots/' + id + '/edit', lots + '/' + id],
    ['/seedlots/registry/A%2FB%20%25%23', lots + '/A%2FB%20%25%23'],
    ['/seedlots/A%2FB%20%25%23/edit/', lots + '/A%2FB%20%25%23'],
  ])('replaces %s just once and preserves the original URL components', async (old, canonical) => {
    const { changes } = open(old + suffix)
    await waitFor(() => expect(changes).toEqual(['REPLACE ' + canonical + suffix]))
    if (canonical === lots) await screen.findByRole('heading', { name: 'Research Seed Lots' }, { timeout: 4000 })
    else if (canonical === lots + '/new') {
      await screen.findByRole('heading', { name: 'Register seed lot' })
      expect(screen.getByRole('alert')).toHaveTextContent(/read and write/)
      expect(get).not.toHaveBeenCalled()
    } else if (canonical.endsWith(id)) {
      await screen.findByRole('heading', { name: lot.seedLotName })
      expect(screen.queryByText(/Current Stock|Adjust Inventory|Delete|27 seed/)).toBeNull()
      expect(screen.queryByRole('link', { name: /Edit/ })).toBeNull()
      if (old.endsWith('/edit')) expect(screen.getByRole('note')).toHaveTextContent(/correction.*identity/i)
      expect(get).toHaveBeenCalledTimes(2)
    } else await screen.findByRole('alert')
    expect(changes).toEqual(['REPLACE ' + canonical + suffix])
    expect(platformTransport.post).not.toHaveBeenCalled()
    expect(platformTransport.put).not.toHaveBeenCalled()
    expect(platformTransport.delete).not.toHaveBeenCalled()
  })

  it('keeps accession context through catalogue, detail, return and browser back', async () => {
    const { router } = open('/seedlots/registry' + suffix)
    const link = await screen.findByRole('link', { name: lot.seedLotName })
    expect(link).toHaveAttribute('href', lots + '/' + id + suffix)
    fireEvent.click(link)
    const back = await screen.findByRole('link', { name: 'Back to Research Seed Lots' })
    expect(back).toHaveAttribute('href', lots + suffix)
    fireEvent.click(back)
    await screen.findByText('Filtered by accession.', { exact: false })
    expect(router.state.location.search + router.state.location.hash).toBe(suffix)
    await act(async () => { await router.navigate(-1) })
    expect(router.state.location.pathname).toBe(lots + '/' + id)
    expect(router.state.location.search + router.state.location.hash).toBe(suffix)
    await act(async () => { await router.navigate(-1) })
    expect(router.state.location.pathname).toBe(lots)
    expect(router.state.location.search + router.state.location.hash).toBe(suffix)
  })

  it('returns from a vault to the same filtered research lot', async () => {
    open('/seed-bank/vault?lotId=' + id + '&germplasmDbId=' + accession + '#stock')
    expect(await screen.findByRole('link', { name: 'Return to seed lot' })).toHaveAttribute('href',
      lots + '/' + id + '?germplasmDbId=' + accession + '#stock')
  })

  it.each(['/seedlots/new', '/seed-operations/lots', '/seedlots/' + id + '/edit', lots, lots + '/new', lots + '/' + id])(
    'keeps anonymous visitors out of %s before any reads', async path => {
      auth.isAuthenticated = false
      open(path)
      await screen.findByText('Sign in')
      expect(get).not.toHaveBeenCalled()
      expect(platformTransport.post).not.toHaveBeenCalled()
    })

  it('denies a signed-in visitor without the accession grant', async () => {
    auth.user.permissions = ['seedbank:movement:write']
    open('/seedlots/' + id)
    expect(await screen.findByRole('alert')).toHaveTextContent(/permission/i)
    expect(get).not.toHaveBeenCalled()
    expect(platformTransport.getJsonWithHeaders).not.toHaveBeenCalled()
  })
})

describe('Seed Bank landing page', () => {
  it('links directly to Research Seed Lots and uses only registered vault and accession reads', async () => {
    get.mockImplementation(async url => {
      if (url.startsWith('/api/v2/seed-bank/accessions/catalog?')) return { data: [], pagination: { total: 14 } }
      if (url === '/api/v2/seed-bank/vaults') return [{ id: crypto.randomUUID(), name: 'One', location: null }]
      throw new Error('Unexpected request ' + url)
    })
    open('/seed-bank/dashboard')
    const link = await screen.findByRole('link', { name: 'Research Seed Lots' })
    expect(link).toHaveAttribute('href', lots)
    await screen.findByText('14')
    expect(screen.getByText('Registered Vaults').parentElement).toHaveTextContent('1')
    expect(screen.getByRole('link', { name: 'Vault Monitoring' })).toHaveAttribute('href', '/seed-bank/monitoring')
    expect(get).toHaveBeenCalledTimes(2)
  })
})

const legacy = vi.hoisted(() => ({ getLots: vi.fn(), getSummary: vi.fn() }))
vi.mock('@/lib/api-client', () => ({ apiClient: { inventoryService: legacy } }))

describe('legacy Seed Bank inventory', () => {
  it.each(['/inventory', '/seed-bank/inventory'])('preserves %s without inventing units, viability or totals', async path => {
    legacy.getLots.mockResolvedValue({ success: true, count: 2, lots: [
      { lot_id: 'OLD-1', quantity: 75, species: 'Rice', storage_location: 'Shelf', status: 'low' },
      { lot_id: 'OLD-2', quantity: 0, unit: 'packets', current_viability: 0, variety: 'Variety', status: 'expired' },
    ] })
    const { router } = open(path)
    await screen.findByText('OLD-1')
    expect(router.state.location.pathname).toBe(path)
    expect(screen.getByRole('heading', { name: 'Legacy Seed Bank Inventory' })).toBeVisible()
    expect(screen.getByText(/unverified/i)).toBeVisible()
    expect(screen.getByText('OLD-1').closest('tr')).toHaveTextContent('75 (unit unknown)')
    expect(screen.getByText('OLD-1').closest('tr')).not.toHaveTextContent(/0%|75 g/)
    expect(screen.getByText('OLD-2').closest('tr')).toHaveTextContent('0 packets')
    expect(screen.getByText('OLD-2').closest('tr')).toHaveTextContent('0%')
    expect(screen.queryByText(/Total Stock|Register seed lot|Receive|Distribute|Stock movements/)).toBeNull()
    expect(legacy.getSummary).not.toHaveBeenCalled()
    expect(get).not.toHaveBeenCalled()
    expect(platformTransport.post).not.toHaveBeenCalled()
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'RICE' } })
    expect(screen.queryByText('OLD-2')).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: /low/i }))
    await waitFor(() => expect(legacy.getLots).toHaveBeenLastCalledWith({ status: 'low' }, expect.any(AbortSignal)))
  })

  it('distinguishes failure, malformed data, empty records and an absent quantity', async () => {
    legacy.getLots.mockRejectedValueOnce(new Error('Unavailable'))
      .mockResolvedValueOnce({ success: false, lots: [] })
      .mockResolvedValueOnce({ success: true, count: 1, lots: [{ lot_id: 'OLD-3', quantity: null }] })
      .mockResolvedValueOnce({ success: true, count: 0, lots: [] })
    open('/inventory')
    for (let i = 0; i < 2; i++) {
      expect(await screen.findByRole('alert')).toHaveTextContent(/legacy inventory unavailable/i)
      expect(screen.queryByText(/no legacy records|0 kg|0%/i)).toBeNull()
      fireEvent.click(screen.getByRole('button', { name: 'Retry' }))
      await waitFor(() => expect(legacy.getLots).toHaveBeenCalledTimes(i + 2))
    }
    const row = (await screen.findByText('OLD-3')).closest('tr')
    expect(row).toHaveTextContent('Unknown')
    expect(row).not.toHaveTextContent(/0 g|0%/)
    fireEvent.click(screen.getByRole('button', { name: /expired/i }))
    await screen.findByText(/No legacy records/)
  })
})
