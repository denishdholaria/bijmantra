import { act, fireEvent, render, screen } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import { comparePassportBatch } from '../../data/passportComparison'
import { PassportBatchComparison } from './PassportBatchComparison'

vi.mock('../../data/passportComparison', () => ({ comparePassportBatch: vi.fn() }))

it('aborts on cancel or unmount and discards late results after retry', async () => {
  const compare = vi.mocked(comparePassportBatch)
  let finish!: (rows: Awaited<ReturnType<typeof comparePassportBatch>>) => void
  compare.mockImplementationOnce(() => new Promise(resolve => { finish = resolve }))
    .mockImplementationOnce(() => new Promise(() => {}))
  const view = render(<PassportBatchComparison batchId="batch" total={21} />)
  fireEvent.click(screen.getByText('Compare whole batch with BrAPI'))
  act(() => compare.mock.calls[0][3](11))
  expect(screen.getByRole('status')).toHaveTextContent('Checked 11 of 21')
  fireEvent.click(screen.getByText('Cancel comparison'))
  expect(compare.mock.calls[0][2].aborted).toBe(true)
  expect(screen.getByRole('status')).toHaveTextContent('cancelled')
  fireEvent.click(screen.getByText('Compare whole batch with BrAPI'))
  await act(async () => finish([]))
  expect(screen.getByRole('status')).toHaveTextContent('Checked 0 of 21')
  expect(screen.queryByText('Download comparison JSON')).toBeNull()
  view.unmount()
  expect(compare.mock.calls[1][2].aborted).toBe(true)
})
