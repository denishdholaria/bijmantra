import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { fireEvent, render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { expect, it, vi } from 'vitest'
import { Dashboard } from './Dashboard'

const { research, query } = vi.hoisted(() => ({
  research: vi.fn(async () => ({ metadata: { pagination: { totalCount: 87 } } })),
  query: vi.fn(async () => ({ result: { data: [] } })),
}))
vi.mock('@/components/FunFacts', () => ({ FunFacts: () => null }))
vi.mock('@/capabilities/plant-breeding/trials', () => ({ trialService: { getTrials: query } }))
vi.mock('@/lib/api-client', () => ({ apiClient: {
  programService: { getPrograms: query }, germplasmService: { getGermplasm: query },
  observationService: { getObservations: query }, seedLotService: { getSeedLots: research },
} }))

it('sends the legacy Seed Co. shortcut to the commercial dashboard without loading research lots', () => {
  const { container } = render(<MemoryRouter><QueryClientProvider client={new QueryClient()}><Dashboard /></QueryClientProvider></MemoryRouter>)
  fireEvent.click(screen.getByRole('button', { name: 'Seed Co.' }))
  expect(research).not.toHaveBeenCalled()
  expect(screen.getByRole('link', { name: /Seed Operations/ })).toHaveAttribute('href', '/seed-operations/dashboard')
  expect(container).not.toHaveTextContent(/seed lot|stock alerts|87/i)
})
