import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { fireEvent, render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { describe, expect, it, vi } from 'vitest'
import { genotypeDatasets } from '../../data/genotype-datasets'
import { AlleleMatrix } from './AlleleMatrix'

vi.mock('../../data/genotype-datasets', () => ({
  genotypeDatasets: { list: vi.fn(), detail: vi.fn(), matrix: vi.fn(), variants: vi.fn(), callSets: vi.fn() },
}))

const id = crypto.randomUUID()
const referenceSetDbId = crypto.randomUUID()
const dataset = {
  variantSetDbId: id, variantSetName: 'Trial', referenceSetDbId, callSetCount: 2, variantCount: 1,
  additionalInfo: { assemblyPUI: 'v1', manifestSHA256: 'a'.repeat(64), callCount: 2 },
}
const variant = {
  variantDbId: crypto.randomUUID(), variantNames: ['M1'], variantSetDbIds: [id], referenceSetDbId,
  referenceDbId: crypto.randomUUID(), referenceName: 'chr1', start: 0, end: 1, referenceBases: 'A', alternateBases: ['C'],
}
const samples = ['A', 'B'].map(callSetName => ({
  callSetName, callSetDbId: crypto.randomUUID(), sampleDbId: crypto.randomUUID(), variantSetDbIds: [id],
}))
const matrix = {
  variantSetDbIds: [id], variantDbIds: [variant.variantDbId], callSetDbIds: samples.map(s => s.callSetDbId),
  dataMatrices: [{ dataMatrixAbbreviation: 'GT', dataMatrix: [['0|1', './.']] }],
  pagination: (['VARIANTS', 'CALLSETS'] as const).map((dimension, i) =>
    ({ dimension, page: 0, pageSize: 25, totalCount: i + 1, totalPages: 1 })),
  unknownString: '.', sepPhased: '|', sepUnphased: '/',
}
function mount() {
  const metadata = { pagination: { currentPage: 0, totalPages: 1 } }
  vi.mocked(genotypeDatasets.detail).mockResolvedValue({ result: dataset })
  vi.mocked(genotypeDatasets.list).mockResolvedValue({ metadata, result: { data: [dataset] } })
  vi.mocked(genotypeDatasets.variants).mockResolvedValue({ metadata, result: { data: [variant] } })
  vi.mocked(genotypeDatasets.callSets).mockResolvedValue({ metadata, result: { data: samples } })
  render(<MemoryRouter initialEntries={['/allelematrix?dataset=' + id]}>
    <QueryClientProvider client={new QueryClient()}><AlleleMatrix /></QueryClientProvider>
  </MemoryRouter>)
}

describe('allele matrix page verification', () => {
  it.each([
    { variantSetDbIds: [crypto.randomUUID()] }, { variantDbIds: [] },
    { callSetDbIds: [...matrix.callSetDbIds].reverse() }, { callSetDbIds: Array(2).fill(samples[0].callSetDbId) },
    { pagination: matrix.pagination.map(axis => ({ ...axis, page: 1 })) },
    { dataMatrices: [] }, { unknownString: '?' },
    ...[['0/1'], ['1/2', '.'], ['=formula', '.'], ['0|1/0', '.'], ['.', '']].map(cells =>
      ({ dataMatrices: [{ dataMatrixAbbreviation: 'GT', dataMatrix: [cells] }] })),
  ])('withholds inconsistent matrix data until retry succeeds (%j)', async change => {
    vi.mocked(genotypeDatasets.matrix).mockResolvedValueOnce({ result: { ...matrix, ...change } }).mockResolvedValue({ result: matrix })
    mount()
    expect(await screen.findByRole('alert')).toHaveTextContent('Could not verify')
    expect(screen.queryByRole('table')).toBeNull()
    expect(screen.queryByRole('button', { name: /Export/ })).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Retry matrix' }))
    expect(await screen.findByText('0|1')).toBeVisible()
    expect(screen.getByText('./.')).toBeVisible()
  })
})
