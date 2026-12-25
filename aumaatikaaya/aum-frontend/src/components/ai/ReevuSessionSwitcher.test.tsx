import { afterEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor, fireEvent } from '@testing-library/react'

import { ReevuSessionSwitcher } from './ReevuSessionSwitcher'

const fetchMock = vi.fn()
vi.stubGlobal('fetch', fetchMock)

afterEach(() => {
  fetchMock.mockReset()
})

function okJson(body: unknown) {
  return { ok: true, status: 200, headers: { get: () => null }, json: async () => body, text: async () => JSON.stringify(body) }
}

describe('ReevuSessionSwitcher', () => {
  it('creates and switches sessions', async () => {
    fetchMock
      .mockResolvedValueOnce(okJson([]))
      .mockResolvedValueOnce(okJson({ id: 's1', user_id: 'u1', created_at: 1 }))
      .mockResolvedValueOnce(okJson([{ id: 's1', user_id: 'u1', created_at: 1 }]))
      .mockResolvedValueOnce(okJson({ id: 's1', user_id: 'u1', created_at: 1 }))

    render(<ReevuSessionSwitcher />)

    fireEvent.click(screen.getByRole('button', { name: /New session/i }))
    await waitFor(() => expect(screen.getByText(/s1/)).toBeTruthy())
    fireEvent.click(screen.getByRole('button', { name: /s1/ }))
    await waitFor(() => expect(screen.getByText(/\(active\)/)).toBeTruthy())
  })
})