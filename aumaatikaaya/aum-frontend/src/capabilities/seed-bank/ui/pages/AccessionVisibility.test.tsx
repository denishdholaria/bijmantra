import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useAuthStore } from '@/platform/auth/auth'
import { platformTransport } from '@/platform/auth/transport'
import { ApiError, ApiErrorType } from '@/shared/lib/api-errors'
import { downloadBlob } from '@/shared/lib/spreadsheet'
import { accessionCatalog } from '../../data/accessionCatalog'
import Accessions from './Accessions'
import AccessionDetail from './AccessionDetail'
import AccessionImport from './AccessionImport'
import AccessionNew from './AccessionNew'
import Dashboard from './Dashboard'

vi.mock('@/platform/auth/auth', async () => {
  const { create } = await import('zustand')
  return { useAuthStore: create(() => ({ authProvider: 'local', user: null })) }
})
vi.mock('@/platform/auth/transport', () => ({
  platformTransport: { get: vi.fn(), request: vi.fn(), getJsonWithHeaders: vi.fn(), getBlobWithHeaders: vi.fn() },
}))
vi.mock('@/shared/lib/spreadsheet', () => ({ downloadBlob: vi.fn() }))

const read = 'germplasm:accession:read'
const write = 'germplasm:accession:write'
const user = {
  id: 'steward', email: 'steward@example.test', full_name: 'Steward', is_demo: false, is_active: true,
  is_superuser: false, tenant_id: 'tenant', organization_id: 'org', permissions: [read, write],
}
const id = crypto.randomUUID()
const batch = crypto.randomUUID()
const saved = { id, number: '0007', name: 'Rice collection', lifecycle_status: 'active' }
const passport = {
  accession_id: id, common_crop_name: 'Rice', germplasm_pui: 'https://example.test/germplasm/0007',
  external_reference_source: 'fixture.catalog', external_reference_id: '000R',
  creation: { batch_id: batch, mode: 'enrich', actor_issuer: 'local', actor_subject: 'original-actor',
    recorded_at: '2026-01-01T00:00:00Z', source_sha256: 'a'.repeat(64) },
}
const base = '/seed-bank/accessions'
const batchUrl = base + '?import_batch_id=' + batch
const detail = base + '/' + id
const get = vi.mocked(platformTransport.get)
const denied = new ApiError('Access denied', ApiErrorType.FORBIDDEN, 403)

function open(url: string) {
  const client = new QueryClient({ defaultOptions: { queries: { staleTime: Infinity, retry: false } } })
  render(<QueryClientProvider client={client}><MemoryRouter initialEntries={[url]}>
    <Routes>
      <Route path={base} element={<Accessions />} />
      <Route path={base + '/:id'} element={<AccessionDetail />} />
      <Route path={base + '/import'} element={<AccessionImport />} />
      <Route path={base + '/new'} element={<AccessionNew />} />
      <Route path="/seed-bank/dashboard" element={<Dashboard />} />
    </Routes>
  </MemoryRouter></QueryClientProvider>)
  return client
}

beforeEach(() => {
  vi.restoreAllMocks()
  vi.resetAllMocks()
  useAuthStore.setState({ user })
  get.mockImplementation(async url => {
    if (url.endsWith('/vaults')) return []
    if (url.endsWith('/' + id)) return saved
    if (url.endsWith('/passport')) return passport
    if (url.endsWith('/field-collection')) return null
    if (url.includes('/catalog?')) return { data: [saved], pagination: { total: 1 } }
    throw new Error('Unexpected request')
  })
})

describe('Access to saved passport data', () => {
  it.each([base, batchUrl, detail])('removes previous records and exports on a denied refresh of %s', async path => {
    const client = open(path)
    await screen.findByText('Rice collection')
    if (path === detail) await screen.findByText('000R')
    get.mockRejectedValue(denied)
    await act(async () => { await client.invalidateQueries() })
    await waitFor(() => expect(screen.queryByText('Rice collection')).toBeNull())
    expect(screen.getByRole('alert')).toHaveTextContent(/access/i)
    expect(screen.queryByText('000R')).toBeNull()
    expect(screen.queryByRole('button', { name: /Export|Compare/ })).toBeNull()
    expect(screen.queryByText('original-actor')).toBeNull()
  })

  it('hides the passport and receipt when the reviewer or organization changes, even with a warm cache', async () => {
    open(detail)
    await screen.findByText('000R')
    get.mockImplementation(() => new Promise(() => {}))
    act(() => useAuthStore.setState({ user: { ...user, tenant_id: 'other', organization_id: 'other' } }))
    expect(screen.queryByText('000R')).toBeNull()
    expect(screen.queryByText('Rice collection')).toBeNull()
    expect(screen.queryByText('original-actor')).toBeNull()
    expect(screen.getByRole('status')).toHaveTextContent('Loading accession')
  })

  it('does not present a previous passport, comparison or receipt following a rejected comparison read', async () => {
    open(detail)
    await screen.findByText('000R')
    vi.mocked(platformTransport.getJsonWithHeaders).mockRejectedValue(denied)
    fireEvent.click(screen.getByRole('button', { name: 'Compare with BrAPI' }))
    await screen.findByRole('alert')
    expect(screen.queryByText(passport.germplasm_pui)).toBeNull()
    expect(screen.queryByText('original-actor')).toBeNull()
    expect(screen.queryByRole('button', { name: /Export/ })).toBeNull()
    expect(screen.queryByRole('link', { name: 'View linked seed lots' })).toBeNull()
  })

  it.each([base, batchUrl, detail])('respects changed grants for the same reviewer at %s', async path => {
    useAuthStore.setState({ user: { ...user, permissions: [read] } })
    open(path)
    await screen.findByText('Rice collection')
    await screen.findByRole('button', { name: /Export/ })
    expect(screen.queryByRole('link', { name: 'Import CSV' })).toBeNull()
    expect(screen.queryByRole('link', { name: 'Register accession' })).toBeNull()
    act(() => useAuthStore.setState({ user: { ...user, permissions: [] } }))
    expect(screen.queryByText('Rice collection')).toBeNull()
    expect(screen.queryByRole('button', { name: /Export|Compare/ })).toBeNull()
    expect(screen.getByRole('alert')).toHaveTextContent(/read permission/i)
  })

  it('refuses mismatched native data even if the request itself succeeds', async () => {
    get.mockImplementation(async url => {
      if (url.endsWith('/passport')) return { ...passport, accession_id: crypto.randomUUID() }
      return url.endsWith('/field-collection') ? null : saved
    })
    open(detail)
    await screen.findByText('Rice collection')
    expect(await screen.findByRole('alert')).toHaveTextContent(/selected accession/i)
    expect(screen.queryByText('000R')).toBeNull()
    expect(screen.queryByText('original-actor')).toBeNull()
  })

  it('checks read access again after a denial without restoring stale records', async () => {
    get.mockRejectedValueOnce(denied)
    open(batchUrl)
    expect(await screen.findByRole('alert')).toHaveTextContent(/access/i)
    expect(screen.queryByText('Rice collection')).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Check access again' }))
    expect(await screen.findByText('Rice collection')).toBeVisible()
    expect(screen.queryByRole('alert')).toBeNull()
  })

  it('removes rows and comparison actions after a denied export but preserves a recoverable network error', async () => {
    const fetchCsv = vi.mocked(platformTransport.getBlobWithHeaders)
      .mockRejectedValueOnce(new Error('Connection lost')).mockRejectedValueOnce(denied)
    open(batchUrl)
    const button = await screen.findByRole('button', { name: 'Export imported passports' })
    fireEvent.click(button)
    expect(await screen.findByRole('alert')).toHaveTextContent('Connection lost')
    expect(screen.getByText('Rice collection')).toBeVisible()
    fireEvent.click(button)
    await waitFor(() => expect(screen.queryByText('Rice collection')).toBeNull())
    expect(fetchCsv).toHaveBeenCalledTimes(2)
    expect(screen.queryByRole('button', { name: /Export|Compare/ })).toBeNull()
    expect(downloadBlob).not.toHaveBeenCalled()
  })

  it('rejects a response for the wrong accession before fetching its passport', async () => {
    get.mockResolvedValueOnce({ ...saved, id: crypto.randomUUID() })
    open(detail)
    expect(await screen.findByRole('alert')).toHaveTextContent(/selected accession/i)
    expect(get).toHaveBeenCalledTimes(1)
    expect(screen.queryByText('Rice collection')).toBeNull()
  })

  it('does not expose write actions on the Seed Bank dashboard for a reader', async () => {
    useAuthStore.setState({ user: { ...user, permissions: [read] } })
    open('/seed-bank/dashboard')
    await screen.findByRole('link', { name: 'Accession Search' })
    expect(screen.queryByRole('link', { name: 'Import Accessions' })).toBeNull()
    expect(screen.queryByRole('link', { name: 'Register Accession' })).toBeNull()
  })

  it('checks write access on a registration bookmark', async () => {
    useAuthStore.setState({ user: { ...user, permissions: [read] } })
    open(base + '/new')
    expect(screen.queryByRole('button', { name: 'Register accession' })).toBeNull()
    expect(screen.getByRole('alert')).toHaveTextContent(/write permission/i)
  })

  it('keeps the import route available to writers who cannot browse the catalogue', async () => {
    useAuthStore.setState({ user: { ...user, permissions: [write] } })
    open(base)
    expect(screen.getByRole('link', { name: 'Import CSV' })).toHaveAttribute('href', base + '/import')
    expect(screen.queryByRole('button', { name: /Export/ })).toBeNull()
    expect(get).not.toHaveBeenCalled()
  })

  it('discards an in-flight batch download when access changes', async () => {
    let finish!: (value: Awaited<ReturnType<typeof accessionCatalog.exportPassportBatch>>) => void
    const download = vi.spyOn(accessionCatalog, 'exportPassportBatch')
      .mockImplementation(() => new Promise(resolve => { finish = resolve }))
    open(batchUrl)
    fireEvent.click(await screen.findByRole('button', { name: /Export imported/ }))
    await waitFor(() => expect(download).toHaveBeenCalled())
    act(() => useAuthStore.setState({ user: { ...user, id: 'different-researcher' } }))
    await act(async () => finish({ id: crypto.randomUUID(), sha256: 'a'.repeat(64), blob: new Blob(['private']) }))
    expect(downloadBlob).not.toHaveBeenCalled()
    expect(screen.queryByText('Verified export receipt')).toBeNull()
  })

  it('allows a write-only member to submit a CSV, without offering batch reads or exports', async () => {
    useAuthStore.setState({ user: { ...user, permissions: [write] } })
    vi.mocked(platformTransport.request).mockResolvedValue({ imported: 1, batch_id: batch })
    open(base + '/import')
    fireEvent.change(screen.getByLabelText('Import mode'), { target: { value: 'register' } })
    const csv = new File(['synthetic'], 'test.csv')
    fireEvent.change(screen.getByLabelText('Accession CSV'), { target: { files: [csv] } })
    fireEvent.submit(screen.getByRole('button', { name: 'Import CSV' }).closest('form')!)
    await screen.findByText('1 passport imported.')
    expect(screen.queryByRole('link', { name: 'Review imported accessions' })).toBeNull()
    expect(screen.queryByRole('button', { name: /Export/ })).toBeNull()
    act(() => useAuthStore.setState({ user: { ...user, permissions: [read] } }))
    expect(screen.queryByRole('button', { name: 'Import CSV' })).toBeNull()
    expect(screen.queryByText('1 passport imported.')).toBeNull()
  })
})
