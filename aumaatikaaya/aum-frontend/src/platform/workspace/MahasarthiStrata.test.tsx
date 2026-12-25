import { fireEvent, render, screen, within } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { MahasarthiStrata } from './MahasarthiStrata'

const mockSystemState = {
  openDesktopTool: vi.fn(),
}

type TestDivision = {
  id: string
  name: string
  description: string
  icon: string
  route: string
  status: 'active'
  version: string
  sections: Array<{
    id: string
    name: string
    route: string
    icon: string
    isAbsolute: boolean
    items: Array<{ id: string; name: string; route: string; icon?: string; isAbsolute: boolean }>
  }>
}

const mockWorkspaceRegistry = vi.hoisted(() => ({
  navigableDivisions: [] as TestDivision[],
}))

vi.mock('framer-motion', () => ({
  AnimatePresence: ({ children }: { children: React.ReactNode }) => <>{children}</>,
  motion: {
    div: ({ children, ...props }: React.HTMLAttributes<HTMLDivElement>) => <div {...props}>{children}</div>,
  },
}))

vi.mock('@/platform/workspace', () => ({
  useDivisionRegistry: () => ({ navigableDivisions: mockWorkspaceRegistry.navigableDivisions }),
  evaluateCapabilityNavigationNode: () => ({ allowed: true }),
}))

vi.mock('@/platform/workspace/workspaceStore', () => ({
  useActiveWorkspace: () => null,
  useWorkspaceStore: () => null,
}))

vi.mock('@/platform/workspace/dockStore', () => ({
  useDockStore: () => ({
    pinnedItems: [{ id: 'stale-shortcut', path: '/removed-page', label: 'Stale shortcut', icon: 'Sprout', isPinned: true }],
    recentItems: [],
  }),
}))

vi.mock('@/platform/workspace/futureDivisions', () => ({
  futureDivisions: [],
}))

vi.mock('@/platform/compute/systemStore', () => ({
  useSystemStore: (selector: (state: typeof mockSystemState) => unknown) => selector(mockSystemState),
}))

vi.mock('./StrataFolder', () => ({
  StrataFolder: ({
    title,
    items,
    onItemClick,
  }: {
    title: string
    items: Array<{ id: string; label: string; icon?: React.ElementType; type: 'folder' | 'link' }>
    onItemClick: (item: { id: string; label: string; type: 'folder' | 'link' }) => void
  }) => (
    <div data-testid="strata-folder">
      <h2>{title}</h2>
      {items.map(item => (
        <button key={item.id} onClick={() => onItemClick(item)}>{item.icon && <item.icon />}{item.label}</button>
      ))}
    </div>
  ),
}))

beforeEach(() => {
  mockWorkspaceRegistry.navigableDivisions = []
})

afterEach(() => {
  vi.restoreAllMocks()
  mockSystemState.openDesktopTool.mockReset()
})

describe('MahasarthiStrata', () => {
  it('does not render the Quick Access bar', () => {
    render(
      <MemoryRouter initialEntries={['/dashboard']}>
        <MahasarthiStrata isOpen={true} onClose={vi.fn()} />
      </MemoryRouter>
    )

    expect(screen.queryByText('Quick Access')).not.toBeInTheDocument()
  })

  it('does not render workbench utilities on desktop routes', () => {
    const onClose = vi.fn()
    const onNavigate = vi.fn()

    render(
      <MemoryRouter initialEntries={['/gateway']}>
        <MahasarthiStrata isOpen={true} onClose={onClose} onNavigate={onNavigate} />
      </MemoryRouter>
    )

    expect(screen.queryByRole('button', { name: 'File System' })).not.toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Editor' })).not.toBeInTheDocument()
    expect(mockSystemState.openDesktopTool).not.toHaveBeenCalled()
  })

  it('hides workbench utilities on normal app routes', () => {
    render(
      <MemoryRouter initialEntries={['/dashboard']}>
        <MahasarthiStrata isOpen={true} onClose={vi.fn()} />
      </MemoryRouter>
    )

    expect(screen.queryByRole('button', { name: 'File System' })).not.toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Editor' })).not.toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Stale shortcut' })).not.toBeInTheDocument()
  })

  it('opens a section when its id matches the parent division id', () => {
    mockWorkspaceRegistry.navigableDivisions = [{
      id: 'soil',
      name: 'Soil',
      description: 'Soil health and nutrient management',
      icon: 'Mountain',
      route: '/soil-analysis',
      status: 'active',
      version: '1.0.0',
      sections: [{
        id: 'soil',
        name: 'Soil & Nutrients',
        route: '/soil-analysis',
        icon: 'Mountain',
        isAbsolute: true,
        items: [
          { id: 'nutrient-dashboard', name: 'Nutrient Dashboard', icon: 'Microscope', route: '/soil-nutrients', isAbsolute: true },
        ],
      }],
    }]

    render(
      <MemoryRouter initialEntries={['/gateway']}>
        <MahasarthiStrata isOpen={true} onClose={vi.fn()} />
      </MemoryRouter>
    )

    fireEvent.click(screen.getByRole('button', { name: 'Soil' }))
    expect(screen.getByRole('heading', { name: 'Soil' })).toBeInTheDocument()

    fireEvent.click(screen.getByRole('button', { name: 'Soil & Nutrients' }))

    expect(screen.getByRole('heading', { name: 'Soil & Nutrients' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Nutrient Dashboard' }).querySelector('svg')).toHaveClass('lucide-microscope')
  })

  it('opens a same-name single-section app directly to its pages', () => {
    mockWorkspaceRegistry.navigableDivisions = [{
      id: 'germplasm',
      name: 'Germplasm',
      description: 'Accessions and collections',
      icon: 'Sprout',
      route: '/germplasm',
      status: 'active',
      version: '1.0.0',
      sections: [{
        id: 'germplasm-core',
        name: 'Germplasm',
        route: '/germplasm',
        icon: 'Sprout',
        isAbsolute: true,
        items: [
          { id: 'germplasm', name: 'Germplasm', route: '/germplasm', isAbsolute: true },
          { id: 'germplasm-new', name: 'New Accession', route: '/germplasm/new', isAbsolute: true },
          { id: 'germplasm-comparison', name: 'Compare', route: '/germplasm-comparison', isAbsolute: true },
          { id: 'germplasm-passport', name: 'Passport', route: '/germplasm-passport', isAbsolute: true },
          { id: 'germplasm-search', name: 'Search', route: '/germplasm-search', isAbsolute: true },
          { id: 'germplasm-collection', name: 'Collection', route: '/germplasm-collection', isAbsolute: true },
        ],
      }],
    }]

    render(
      <MemoryRouter initialEntries={['/gateway']}>
        <MahasarthiStrata isOpen={true} onClose={vi.fn()} />
      </MemoryRouter>
    )

    fireEvent.click(screen.getByRole('button', { name: 'Germplasm' }))

    const availablePages = within(screen.getByTestId('strata-folder'))
      .getAllByRole('button')
      .map(button => button.textContent?.trim())
    expect(availablePages).toEqual([
      'Germplasm',
      'New Accession',
      'Compare',
      'Passport',
      'Search',
      'Collection',
    ])
  })
})
