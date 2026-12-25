import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import Dashboard from './Dashboard'
import Warehouse from './Warehouse'
import StockAlerts from './StockAlerts'
import CreateDispatch from './CreateDispatch'

const { inventory, lots, firms, unsupported } = vi.hoisted(() => ({
  inventory: vi.fn(), lots: vi.fn(), firms: vi.fn(), unsupported: vi.fn(),
}))
vi.mock('@/lib/api-client', () => ({ apiClient: {
  inventoryService: { getAlerts: inventory },
  traceabilityService: { getTraceabilityLots: lots },
  dispatchService: { getFirms: firms, getDispatchStatistics: unsupported },
  processingService: { getProcessingStatistics: unsupported },
  qualityControlService: { getQCSummary: unsupported, getQCSamples: unsupported },
  warehouseService: { getLocations: unsupported, getSummary: unsupported },
} }))

function open(Page: typeof Dashboard) {
  const cache = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  cache.setQueryData(['warehouse-summary'], { total_lots: 91, alerts_count: 7 })
  cache.setQueryData(['seedlots'], { name: 'Research-only', quantity: 87 })
  return render(<MemoryRouter><QueryClientProvider client={cache}><Page /></QueryClientProvider></MemoryRouter>)
}

beforeEach(() => {
  vi.resetAllMocks()
  inventory.mockResolvedValue({ alert_count: 87, alerts: [{ lot_id: 'Research-only', message: 'Low stock' }] })
  unsupported.mockResolvedValue([])
  firms.mockResolvedValue({ data: [] })
  lots.mockRejectedValue(new Error('Unavailable'))
})

describe('commercial inventory isolation', () => {
  it.each([['Seed Operations', Dashboard], ['Warehouse', Warehouse], ['Stock Alerts', StockAlerts]] as const)(
    'shows unavailability on %s without requesting stocks or reusing cached numbers', (name, Page) => {
      const { container } = open(Page)
      expect(inventory).not.toHaveBeenCalled()
      expect(unsupported).not.toHaveBeenCalled()
      expect(screen.getByRole('heading', { name, level: 1 })).toBeVisible()
      expect(screen.getByText('Commercial inventory unavailable')).toBeVisible()
      expect(container).not.toHaveTextContent(/research|seed lot|low stock|total lots|no alerts|\d/i)
      for (const link of screen.getAllByRole('link')) {
        expect(link.getAttribute('href')).toMatch(/^\/seed-operations\/(?!lots)/)
      }
    })

  it('retains the commercial actions and separate warehouse and alert views', () => {
    open(Dashboard)
    for (const route of ['samples', 'testing', 'quality-gate', 'track', 'dispatch', 'batches', 'warehouse', 'alerts']) {
      expect(screen.getAllByRole('link').some(link => link.getAttribute('href') === '/seed-operations/' + route)).toBe(true)
    }
  })

  it('keeps failed commercial availability distinct from an empty dispatch list', async () => {
    open(CreateDispatch)
    expect(await screen.findByText('Commercial inventory unavailable')).toBeVisible()
    expect(screen.queryByText('No lots available')).toBeNull()
    expect(screen.queryByText(/0 kg/)).toBeNull()
    expect(inventory).not.toHaveBeenCalled()
  })

  it('preserves a confirmed empty dispatch list', async () => {
    lots.mockResolvedValue({ data: [] })
    open(CreateDispatch)
    expect(await screen.findByText('No lots available')).toBeVisible()
    expect(inventory).not.toHaveBeenCalled()
  })

  it('does not make research-shaped or malformed responses available for dispatch', async () => {
    lots.mockResolvedValue({ data: [{ seedLotDbId: 'private', amount: 87, units: 'seed' }] })
    const { container } = open(CreateDispatch)
    expect(await screen.findByText('Commercial inventory unavailable')).toBeVisible()
    expect(container).not.toHaveTextContent(/private|87|0 kg/)
  })
})
