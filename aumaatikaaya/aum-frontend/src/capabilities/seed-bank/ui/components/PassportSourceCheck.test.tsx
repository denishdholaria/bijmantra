import { act, fireEvent, render, screen } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { accessionCsvSha256, maxPassportExchangeCsvBytes } from '../../data/accessionCatalog'
import { PassportSourceCheck } from './PassportSourceCheck'

vi.mock('../../data/accessionCatalog', () => ({
  accessionCsvSha256: vi.fn(),
  maxPassportExchangeCsvBytes: 2 * 1024 * 1024,
}))

const digest = vi.mocked(accessionCsvSha256)
const expected = 'a'.repeat(64)
const match = 'Exact match for this import batch.'
function select(...files: File[]) {
  fireEvent.change(screen.getByLabelText('Original CSV file'), { target: { files } })
}

describe('Passport source verification', () => {
  beforeEach(() => {
    digest.mockReset()
    render(<PassportSourceCheck expected={expected} />)
  })

  it('discards a delayed result for a previous file and clears on deselection', async () => {
    let finish!: (value: string) => void
    digest.mockReturnValueOnce(new Promise(resolve => { finish = resolve })).mockResolvedValueOnce('b'.repeat(64))
    select(new File(['first'], 'original.csv'))
    expect(screen.getByRole('status')).toHaveTextContent('Checking file')
    select(new File(['second'], 'original.csv'))
    expect(await screen.findByRole('alert')).toHaveTextContent('differs')
    await act(async () => finish(expected))
    expect(screen.queryByText(match)).toBeNull()
    expect(screen.getByRole('alert')).toHaveTextContent('differs')
    select()
    expect(screen.queryByRole('alert')).toBeNull()
  })

  it('clears a match on read failure and refuses invalid sizes before hashing', async () => {
    digest.mockResolvedValueOnce(expected).mockRejectedValueOnce(new Error('File unavailable'))
    select(new File(['valid'], 'original.csv'))
    expect(await screen.findByText(match)).toBeVisible()
    select(new File(['missing'], 'original.csv'))
    expect(await screen.findByRole('alert')).toHaveTextContent('Could not verify')
    expect(screen.queryByText(match)).toBeNull()
    for (const size of [0, maxPassportExchangeCsvBytes + 1]) {
      select(new File([new Uint8Array(size)], 'original.csv'))
      expect(screen.getByRole('alert')).toHaveTextContent('up to 2 MiB')
    }
    expect(digest).toHaveBeenCalledTimes(2)
  })
})
