import { act, fireEvent, render, screen } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { MemoryRouter } from 'react-router-dom'

import { useCapabilityAccessStore } from '@/platform/auth/capabilityAccessStore'
import { ShellSidebar } from '../ShellSidebar'

const compact = vi.hoisted(() => vi.fn(() => false))
vi.mock('@/shared/hooks/useMediaQuery', () => ({ useMediaQuery: compact }))

const mockSidebarState = vi.hoisted(() => ({
  sidebarCollapsed: false,
  toggleSidebar: vi.fn(),
}))

vi.mock('@/platform/workspace/navigation-source', () => {
  const navigationTree = [
    {
      id: 'breeding',
      label: 'Breeding',
      icon: 'Wheat',
      path: '/programs',
      divisionId: 'breeding',
      description: 'Breeding programs and trials',
      children: [
        {
          id: 'breeding-workflows',
          label: 'Breeding Workflows',
          path: '/programs',
          parentPath: '/programs',
          divisionId: 'breeding',
          children: [
            {
              id: 'programs',
              label: 'Programs',
              path: '/programs',
              parentPath: '/programs',
              divisionId: 'breeding',
            },
          ],
        },
        {
          id: 'crossing',
          label: 'Crossing',
          path: '/crosses',
          parentPath: '/programs',
          divisionId: 'breeding',
          children: [
            {
              id: 'crosses',
              label: 'Crosses',
              path: '/crosses',
              parentPath: '/crosses',
              divisionId: 'breeding',
            },
            {
              id: 'planned-crosses',
              label: 'Planned Crosses',
              path: '/plannedcrosses',
              parentPath: '/crosses',
              divisionId: 'breeding',
            },
            {
              id: 'cross-results',
              label: 'Cross Results',
              path: '/crosses/results',
              parentPath: '/crosses',
              divisionId: 'breeding',
            },
          ],
        },
      ],
    },
    {
      id: 'knowledge',
      label: 'Knowledge',
      icon: 'BookOpen',
      path: '/knowledge',
      divisionId: 'knowledge',
      description: 'Knowledge apps',
      children: [
        {
          id: 'knowledge-graph',
          label: 'Knowledge Graph',
          path: '/knowledge-graph',
          parentPath: '/knowledge',
          divisionId: 'knowledge',
        },
      ],
    },
  ]

  return {
    navigationTree,
    buildNavigationTree: () => navigationTree,
  }
})

vi.mock('@/platform/compute/systemStore', () => ({
  useSystemStore: () => mockSidebarState,
}))

describe('ShellSidebar', () => {
  beforeEach(() => {
    useCapabilityAccessStore.getState().reset()
    mockSidebarState.sidebarCollapsed = false
    mockSidebarState.toggleSidebar.mockReset()
  })

  it('keeps sibling sections visible and expands the matching group on deep routes', () => {
    render(
      <MemoryRouter initialEntries={['/crosses/CROSS-1']}>
        <ShellSidebar />
      </MemoryRouter>
    )

    expect(screen.getByText('Sections')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /Breeding Workflows/ })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /Crossing/ })).toHaveAttribute('aria-expanded', 'true')
    expect(screen.getByRole('button', { name: /Crossing/ })).toHaveAttribute('aria-current', 'location')
    expect(screen.getByRole('link', { name: 'Crosses' })).toHaveAttribute('aria-current', 'page')
    expect(screen.getByRole('link', { name: 'Planned Crosses' })).not.toHaveAttribute('aria-current')
    expect(screen.getByText('Planned Crosses')).toBeInTheDocument()
  })

  it('marks only the longest matching page as current on detail routes', () => {
    render(
      <MemoryRouter initialEntries={['/crosses/results/42']}>
        <ShellSidebar />
      </MemoryRouter>
    )

    expect(screen.getByRole('link', { name: 'Cross Results' })).toHaveAttribute('aria-current', 'page')
    expect(screen.getByRole('link', { name: 'Crosses' })).not.toHaveAttribute('aria-current')
  })

  it('keeps active navigation synchronized when moving between sibling sections', () => {
    render(
      <MemoryRouter initialEntries={['/programs']}>
        <ShellSidebar />
      </MemoryRouter>
    )

    expect(screen.getByRole('link', { name: 'Programs' })).toHaveAttribute('aria-current', 'page')
    fireEvent.click(screen.getByRole('button', { name: /Crossing/ }))
    fireEvent.click(screen.getByRole('link', { name: 'Crosses' }))

    expect(screen.getByRole('button', { name: /Crossing/ })).toHaveAttribute('aria-expanded', 'true')
    expect(screen.getByRole('button', { name: /Crossing/ })).toHaveAttribute('aria-current', 'location')
    expect(screen.getByRole('link', { name: 'Crosses' })).toHaveAttribute('aria-current', 'page')
    expect(screen.getByRole('button', { name: /Breeding Workflows/ })).toBeInTheDocument()
  })

  it('expands locally on narrow screens without changing desktop preferences', () => {
    compact.mockReturnValue(true)
    try {
      render(<MemoryRouter initialEntries={['/programs']}><ShellSidebar /></MemoryRouter>)
      fireEvent.click(screen.getByRole('button', { name: 'Expand sidebar' }))
      fireEvent.click(screen.getByRole('button', { name: 'Collapse sidebar' }))
      expect(screen.getByRole('button', { name: 'Expand sidebar' })).toBeVisible()
      expect(mockSidebarState.toggleSidebar).not.toHaveBeenCalled()
    } finally {
      compact.mockReturnValue(false)
    }
  })

  it('provides labeled collapse and expand controls', () => {
    const { rerender } = render(
      <MemoryRouter initialEntries={['/crosses']}>
        <ShellSidebar />
      </MemoryRouter>,
    )

    fireEvent.click(screen.getByRole('button', { name: 'Collapse sidebar' }))
    expect(mockSidebarState.toggleSidebar).toHaveBeenCalledOnce()

    mockSidebarState.sidebarCollapsed = true
    rerender(
      <MemoryRouter initialEntries={['/crosses']}>
        <ShellSidebar />
      </MemoryRouter>,
    )

    expect(screen.getByRole('button', { name: 'Expand sidebar' })).toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'Breeding' })).toHaveAttribute('aria-current', 'location')
  })

  it('filters capability-owned shell entries from install state', () => {
    const { rerender } = render(
      <MemoryRouter initialEntries={['/knowledge']}>
        <ShellSidebar />
      </MemoryRouter>
    )

    expect(screen.queryByText('Knowledge Graph')).not.toBeInTheDocument()

    act(() => {
      useCapabilityAccessStore.setState({
        accessContext: {
          installedCapabilities: ['intelligence_fabric.knowledge_graph'],
          grantedPermissions: [],
          dataScopes: [],
        },
      })
    })

    rerender(
      <MemoryRouter initialEntries={['/knowledge']}>
        <ShellSidebar />
      </MemoryRouter>
    )

    expect(screen.getByText('Knowledge Graph')).toBeInTheDocument()
  })
})
