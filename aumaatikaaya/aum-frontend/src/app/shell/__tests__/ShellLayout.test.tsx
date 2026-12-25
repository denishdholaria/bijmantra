import { fireEvent, render, screen } from '@testing-library/react'
import { Link, MemoryRouter, Route, Routes } from 'react-router-dom'
import { expect, it, vi } from 'vitest'
import { ShellLayout } from '../ShellLayout'

vi.mock('@/components/navigation/MahasarthiBreadcrumbs', () => ({
  Breadcrumbs: () => null,
}))

function BrokenPage(): never {
  throw new Error('Route render failed')
}

it('clears a page render failure when navigating to another page', async () => {
  const consoleError = vi.spyOn(console, 'error').mockImplementation(() => {})
  try {
    render(
      <MemoryRouter initialEntries={['/broken']}>
        <Link to="/healthy">Open healthy page</Link>
        <ShellLayout>
          <Routes>
            <Route path="/broken" element={<BrokenPage />} />
            <Route path="/healthy" element={<h1>Healthy page</h1>} />
          </Routes>
        </ShellLayout>
      </MemoryRouter>,
    )

    expect(screen.getByRole('alert')).toHaveTextContent('Something went wrong loading this page.')
    fireEvent.click(screen.getByRole('link', { name: 'Open healthy page' }))

    expect(await screen.findByRole('heading', { name: 'Healthy page' })).toBeInTheDocument()
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  } finally {
    consoleError.mockRestore()
  }
})
