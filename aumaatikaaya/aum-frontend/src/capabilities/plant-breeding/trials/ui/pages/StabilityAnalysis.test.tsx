import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'

import { StabilityAnalysis } from './StabilityAnalysis'

const stabilityService = vi.hoisted(() => ({
  getVarieties: vi.fn(async () => {
    await new Promise(resolve => setTimeout(resolve, 0))
    return { varieties: [] }
  }),
  getMethods: vi.fn(async () => ({ methods: [] })),
  getRecommendations: vi.fn(async () => ({ recommendations: {} })),
  getComparison: vi.fn(async () => ({ comparison: [], correlation_matrix: {} })),
  analyze: vi.fn(async () => ({ variety_count: 0 })),
}))

vi.mock('@/lib/api-client', () => ({
  apiClient: { stabilityAnalysisService: stabilityService },
}))

describe('StabilityAnalysis loading transition', () => {
  it('keeps hook order stable while the initial query resolves', async () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })

    render(
      <QueryClientProvider client={queryClient}>
        <StabilityAnalysis />
      </QueryClientProvider>,
    )

    expect(await screen.findByRole('heading', { name: 'Stability Analysis' })).toBeInTheDocument()
  })
})