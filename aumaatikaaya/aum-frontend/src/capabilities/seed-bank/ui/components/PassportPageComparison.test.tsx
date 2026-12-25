import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, fireEvent, render, screen } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { comparePassportPage } from '../../data/passportComparison'
import { PassportPageComparison } from './PassportPageComparison'

vi.mock('../../data/passportComparison', () => ({ comparePassportPage: vi.fn() }))

const compare = vi.mocked(comparePassportPage)
const entries = [{ id: 'accession', number: '0007' }]
const props = { batchId: 'original', scope: 'reader', page: 1, search: '', entries }
const result = [{
  ...entries[0], profile: 'Compatibility', differences: [], omissions: ['genus'],
  nativeReceipt: 'receipt', brapiReceipt: null,
}]

function mount() {
  const client = new QueryClient()
  const view = (overrides = {}) => (
    <QueryClientProvider client={client}>
      <PassportPageComparison {...props} {...overrides} />
    </QueryClientProvider>
  )
  const { rerender } = render(view())
  return (overrides: Partial<typeof props>) => rerender(view(overrides))
}

describe('Passport page report lifetime', () => {
  beforeEach(() => { compare.mockReset() })

  it.each([
    { scope: 'colleague' }, { batchId: 'other' }, { page: 2 }, { search: '0007' },
    { entries: [{ id: 'other-id', number: '0007' }] },
  ])('clears results on %o without making unrequested reads', async change => {
    compare.mockResolvedValueOnce(result)
    const update = mount()
    expect(compare).not.toHaveBeenCalled()
    fireEvent.click(screen.getByRole('button'))
    expect(await screen.findByRole('listitem')).toHaveTextContent('Omitted by BrAPI — genus')
    expect(screen.getByRole('listitem')).toHaveTextContent('Compatibility reads have no passport receipt.')
    update(change)
    expect(screen.queryByRole('listitem')).toBeNull()
    expect(screen.queryByRole('status')).toBeNull()
    expect(compare).toHaveBeenCalledTimes(1)
  })

  it('cancels the old request when the reader changes and ignores late results', async () => {
    let finish!: (value: typeof result) => void
    compare.mockReturnValueOnce(new Promise(resolve => { finish = resolve }))
    const update = mount()
    fireEvent.click(screen.getByRole('button'))
    const signal = compare.mock.calls[0][2]
    expect(signal.aborted).toBe(false)
    update({ scope: 'colleague' })
    expect(signal.aborted).toBe(true)
    await act(async () => finish(result))
    expect(screen.queryByRole('listitem')).toBeNull()
    expect(compare).toHaveBeenCalledTimes(1)
  })
})
