import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen, waitFor } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'

import { Variants } from './Variants'

const { getVariants, getReferences } = vi.hoisted(() => ({
  getVariants: vi.fn(),
  getReferences: vi.fn(),
}))

vi.mock('@/lib/api-client', () => ({
  apiClient: {
    genotypingResultsService: {
      getVariants,
      getVariantSets: vi.fn().mockResolvedValue({ result: { data: [] } }),
    },
    genomicMapService: {
      getReferences,
    },
  },
}))

describe('Variants without a selected workspace', () => {
  it('loads the page and its organization-scoped data', async () => {
    getVariants.mockResolvedValue({ result: { data: [] }, metadata: { pagination: { totalCount: 0 } } })
    getReferences.mockResolvedValue({ result: { data: [] } })
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })

    render(
      <QueryClientProvider client={queryClient}>
        <Variants />
      </QueryClientProvider>,
    )

    expect(screen.getByRole('heading', { name: 'Variants' })).toBeInTheDocument()
    expect(screen.queryByText('No Workspace Selected')).not.toBeInTheDocument()
    await waitFor(() => {
      expect(getVariants).toHaveBeenCalledOnce()
      expect(getReferences).toHaveBeenCalledOnce()
    })
  })
})