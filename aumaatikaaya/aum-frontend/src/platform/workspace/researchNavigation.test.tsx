import { fireEvent, render, renderHook, screen } from '@testing-library/react'
import { createMemoryRouter, MemoryRouter, RouterProvider } from 'react-router-dom'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { searchService } from '@/platform/search/search'
import { Breadcrumbs as SharedTrail, BreadcrumbsCompact, useBreadcrumbs } from '@/shared/ui/Breadcrumbs'
import { ContextSidebar } from '@/shared/ui/ContextSidebar'
import { EntityPreviewCard } from '@/shared/ui/EntityPreviewCard'
import { smartNavCategories, useSmartNav } from '@/components/SmartNavigation'
import { Breadcrumbs } from './MahasarthiBreadcrumbs'
import { MahasarthiSearch } from './MahasarthiSearch'

vi.mock('@/app/shell', () => ({ DivisionNavigation: () => null }))
vi.mock('./workspaceStore', () => ({ useActiveWorkspace: () => ({ name: 'Seed Commerce', landingRoute: '/seed-operations/dashboard' }) }))

const name = 'Research Seed Lots'
const path = '/seed-bank/lots'
const suffix = '?germplasmDbId=one%20two#stock'
const detail = path + '/' + crypto.randomUUID() + suffix
afterEach(() => localStorage.clear())

describe('research lot entry points', () => {
  it.each([['shell', Breadcrumbs], ['shared', SharedTrail], ['mobile', BreadcrumbsCompact]] as const)(
    'uses a filtered Seed Bank breadcrumb in %s', (_, Trail) => {
      render(<MemoryRouter initialEntries={[detail]}><Trail /></MemoryRouter>)
      expect(screen.getByRole('link', { name })).toHaveAttribute('href', path + suffix)
      expect(screen.queryByText('Seed Commerce')).toBeNull()
    })

  it('uses a single commercial breadcrumb with the mounted division name', () => {
    render(<MemoryRouter initialEntries={['/seed-operations/warehouse']}><Breadcrumbs /></MemoryRouter>)
    expect(screen.getAllByText('Seed Operations')).toHaveLength(1)
    expect(screen.queryByText('Seed Commerce')).toBeNull()
    expect(screen.queryByText('Seed Bank')).toBeNull()
  })

  it('uses the same label and context in the breadcrumb hook', () => {
    const { result } = renderHook(useBreadcrumbs, {
      wrapper: ({ children }) => <MemoryRouter initialEntries={[detail]}>{children}</MemoryRouter>,
    })
    expect(result.current).toContainEqual({ label: name, path: path + suffix })
  })

  it('identifies registration under the same catalogue', () => {
    render(<MemoryRouter initialEntries={[path + '/new' + suffix]}><Breadcrumbs /></MemoryRouter>)
    expect(screen.getByRole('link', { name })).toHaveAttribute('href', path + suffix)
    expect(screen.getByText('Register seed lot')).toHaveAttribute('aria-current', 'page')
  })

  it('indexes one Seed Bank destination for both current and familiar search terms', async () => {
    for (const term of [name, 'seedlots', 'seed lot registry']) {
      const results = await searchService.search(term)
      expect(results.filter(result => result.id === 'seedlots')).toMatchObject([{ title: name, path }])
    }
    const items = smartNavCategories.flatMap(category => category.items.filter(item => item.label === name ||
      /^\/(?:seedlots|seed-operations\/lots)/.test(item.path)).map(item => [category.title, item.label, item.path]))
    expect(items).toEqual([['Seed Bank', name, path]])
  })

  it('navigates from the mobile search overlay', async () => {
    const router = createMemoryRouter([{ path: '*', element: <MahasarthiSearch isOpen onClose={vi.fn()} /> }])
    render(<RouterProvider router={router} />)
    fireEvent.change(screen.getByPlaceholderText('Search pages, actions...'), { target: { value: 'seed lots' } })
    fireEvent.click(await screen.findByText(name))
    expect(router.state.location.pathname).toBe(path)
  })

  it('keeps the canonical destination in saved navigation', () => {
    localStorage.setItem('bijmantra-favorites', JSON.stringify(['/programs', '/seedlots', '/seed-operations/lots', '/help']))
    localStorage.setItem('bijmantra-recent-pages', JSON.stringify(['/seedlots/registry', '/help']))
    const { result } = renderHook(useSmartNav, { wrapper: ({ children }) =>
      <MemoryRouter initialEntries={['/trials']}>{children}</MemoryRouter> })
    expect(result.current.favorites).toEqual(['/programs', path, '/help'])
    expect(result.current.recentPages).toEqual(['/trials', path, '/help'])
  })

  it('links from germplasm context to Seed Bank', () => {
    render(<MemoryRouter initialEntries={['/germplasm']}><ContextSidebar /></MemoryRouter>)
    expect(screen.getByRole('link', { name: /Research Seed Lots/ })).toHaveAttribute('href', path)
  })

  it.each([true, false])('opens the same lot from a preview (compact=%s)', compact => {
    const router = createMemoryRouter([{ path: '*', element:
      <EntityPreviewCard compact={compact} id="a/b" type="seedlot" name="Test lot" /> }])
    render(<RouterProvider router={router} />)
    fireEvent.click(screen.getByRole('button', { name: 'Test lot' }))
    expect(router.state.location.pathname).toBe(path + '/a%2Fb')
  })
})
