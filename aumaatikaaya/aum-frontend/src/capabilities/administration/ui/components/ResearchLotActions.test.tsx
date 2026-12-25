import { fireEvent, render, screen } from '@testing-library/react'
import { createMemoryRouter, MemoryRouter, RouterProvider } from 'react-router-dom'
import { describe, expect, it, vi } from 'vitest'
import { EntityContextMenu } from './EntityContextMenu'
import { breedingQuickActions, QuickActions } from './QuickActions'

describe('research lot actions', () => {
  it('links from breeding to the Seed Bank catalogue', () => {
    render(<MemoryRouter><QuickActions actions={breedingQuickActions} /></MemoryRouter>)
    expect(screen.getByRole('link', { name: /Research Seed Lots/ })).toHaveAttribute('href', '/seed-bank/lots')
  })

  it('opens the research lot without legacy edit, duplicate or delete actions', async () => {
    const router = createMemoryRouter([{ path: '*', element: <EntityContextMenu entityType="seedlot" entityId="a/b"
      onDelete={vi.fn()} onClone={vi.fn()} onEdit={vi.fn()}><button>Lot</button></EntityContextMenu> }])
    render(<RouterProvider router={router} />)
    fireEvent.contextMenu(screen.getByRole('button', { name: 'Lot' }))
    const view = await screen.findByRole('menuitem', { name: /View Details/ })
    expect(screen.queryByRole('menuitem', { name: /Edit|Duplicate|Delete/ })).toBeNull()
    fireEvent.click(view)
    expect(router.state.location.pathname).toBe('/seed-bank/lots/a%2Fb')
  })
})
