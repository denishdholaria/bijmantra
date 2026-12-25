import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { accessionCatalog, accessionCsvSha256 } from '../../data/accessionCatalog'
import AccessionImport from './AccessionImport'

vi.mock('@/platform/auth/auth', () => {
  const auth = { authProvider: 'local', user: {
    id: 'tester', tenant_id: 'tenant', permissions: ['germplasm:accession:read', 'germplasm:accession:write'],
  } }
  return { useAuthStore: Object.assign((select: (state: typeof auth) => unknown) => select(auth), { getState: () => auth }) }
})
vi.mock('../../data/accessionCatalog', async importOriginal => ({
  ...await importOriginal<typeof import('../../data/accessionCatalog')>(),
  accessionCsvSha256: vi.fn(),
  accessionCatalog: { lifecycle: vi.fn(), previewPassportImport: vi.fn(), importPassport: vi.fn() },
}))
vi.mock('@/platform/auth/transport', () => ({ platformTransport: {} }))

const preview = vi.mocked(accessionCatalog.previewPassportImport)
const submit = vi.mocked(accessionCatalog.importPassport)
const hash = vi.mocked(accessionCsvSha256)
const file = new File(['sample'], 'accessions.csv')
const checked: Awaited<ReturnType<typeof preview>> = {
  valid: 1,
  records: [{ record: 2, number: '007', name: null, common_crop_name: 'Rice', germplasm_pui: 'https://example.test/007' }],
  review_sha256: 'a'.repeat(64),
  visibility: { profile: 'passport', optional_fields: [], source_sha256: 'b'.repeat(64) },
}
const choose = (csv: File) => fireEvent.change(screen.getByLabelText('Accession CSV'), { target: { files: [csv] } })
const check = () => fireEvent.click(screen.getByRole('button', { name: 'Check CSV' }))
const importButton = () => screen.getByRole('button', { name: 'Import CSV' })

describe('Passport CSV review', () => {
  beforeEach(() => {
    sessionStorage.clear()
    preview.mockReset().mockResolvedValue(checked)
    hash.mockReset().mockResolvedValue('b'.repeat(64))
    submit.mockReset().mockResolvedValue({ imported: 1, batch_id: 'batch' })
    render(<MemoryRouter><QueryClientProvider client={new QueryClient()}>
      <AccessionImport />
    </QueryClientProvider></MemoryRouter>)
    fireEvent.change(screen.getByLabelText('Import mode'), { target: { value: 'register' } })
    choose(file)
  })

  it.each([
    { review_sha256: undefined }, { visibility: undefined }, { records: undefined }, { valid: 2 },
  ])('blocks partial review %o until a fresh check succeeds', async partial => {
    preview.mockResolvedValueOnce({ ...checked, ...partial })
    check()
    expect(await screen.findByRole('alert')).toBeVisible()
    expect(screen.queryByRole('status')).toBeNull()
    expect(screen.queryByRole('region', { name: 'Review validated records' })).toBeNull()
    expect(importButton()).toBeDisabled()
    fireEvent.submit(importButton().closest('form')!)
    check()
    await screen.findByText('1 passport is ready to import.')
    expect(hash).not.toHaveBeenCalled()
    expect(submit).not.toHaveBeenCalled()
    expect(importButton()).toBeEnabled()
  })

  const target = {
    record: 2, number: '007', accession_id: '018f5f31-a61b-7cc2-9f6e-6f7a8d000001',
    name: 'Kept name', lifecycle_status: 'active' as const,
  }
  function enrich() {
    fireEvent.change(screen.getByLabelText('Import mode'), { target: { value: 'enrich' } })
    choose(file)
    check()
  }

  it.each([
    undefined, [], [{ ...target, record: 3 }], [{ ...target, number: '7' }],
  ])('blocks enrichment if the resolved identities are missing or misaligned (%j)', async targets => {
    preview.mockResolvedValueOnce({ ...checked, targets })
    enrich()
    expect(await screen.findByRole('alert')).toHaveTextContent('Could not match')
    expect(importButton()).toBeDisabled()
    expect(screen.queryByText(target.name)).toBeNull()
  })

  it('shows the specific accession for each row and flags retired accessions', async () => {
    preview.mockResolvedValueOnce({
      ...checked, valid: 2,
      records: [...checked.records!, { ...checked.records![0], record: 3, number: '008' }],
      targets: [target, {
        ...target, record: 3, number: '008', name: null, lifecycle_status: 'retired',
        accession_id: '018f5f31-a61b-7cc2-9f6e-6f7a8d000002',
      }],
    })
    enrich()
    expect(await screen.findByText('Kept name')).toBeVisible()
    expect(screen.getByText(target.accession_id)).toBeVisible()
    expect(screen.getByText(/Retired accessions in this file/)).toBeVisible()
    const history = vi.mocked(accessionCatalog.lifecycle)
    expect(history).not.toHaveBeenCalled()
    history.mockResolvedValueOnce([{
      id: 'event', accession_id: target.accession_id, event_type: 'restored', occurred_at: '2026-12-15 12:00:00+00',
      actor_id: null, reason: null, note: null,
    }])
    fireEvent.click(screen.getByRole('button', { name: 'Show status history' }))
    expect(await screen.findByText('Account not recorded')).toBeVisible()
    expect(screen.getByText('Reason not recorded')).toBeVisible()
    expect(history).toHaveBeenCalledWith(target.accession_id, expect.any(AbortSignal))
    fireEvent.change(screen.getByLabelText('CSV record'), { target: { value: '1' } })
    expect(screen.queryByText('Account not recorded')).toBeNull()
    expect(screen.getByRole('button', { name: 'Show status history' })).toHaveAttribute('aria-expanded', 'false')
    expect(screen.getByText('008')).toBeVisible()
    expect(screen.getByText('Retired')).toBeVisible()
    expect(screen.queryByText(target.name)).toBeNull()
    expect(screen.queryByText(target.accession_id)).toBeNull()
  })

  it('keeps file-only review for a writer without accession read access', async () => {
    preview.mockResolvedValueOnce({ ...checked, targets: null })
    enrich()
    expect(await screen.findByText(/requires accession read permission/)).toBeVisible()
    expect(screen.queryByRole('button', { name: 'Show status history' })).toBeNull()
    expect(screen.queryByText('Existing Seed Bank accession')).toBeNull()
    expect(importButton()).toBeEnabled()
  })

  it('keeps the review on retry even if hashing failed before creating a request key', async () => {
    check()
    await screen.findByText('1 passport is ready to import.')
    hash.mockRejectedValueOnce(new Error('Cannot read CSV'))
    fireEvent.submit(importButton().closest('form')!)
    expect(await screen.findByRole('alert')).toHaveTextContent('Cannot read CSV')
    expect(submit).not.toHaveBeenCalled()
    fireEvent.submit(importButton().closest('form')!)
    await waitFor(() => expect(submit).toHaveBeenCalledWith(file, 'register', expect.any(String), checked.review_sha256))
    expect(await screen.findByRole('status')).toHaveTextContent('1 passport imported.')
  })

  it('allows direct import of a new selection after a failed check', async () => {
    preview.mockRejectedValueOnce(new Error('Check unavailable'))
    check()
    await screen.findByRole('alert')
    expect(importButton()).toBeDisabled()
    const replacement = new File(['replacement'], 'other.csv')
    choose(replacement)
    expect(screen.queryByRole('alert')).toBeNull()
    fireEvent.submit(importButton().closest('form')!)
    await waitFor(() => expect(submit).toHaveBeenCalledWith(replacement, 'register', expect.any(String), undefined))
  })
})
