import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useDockStore, type DockItem } from './dockStore'
import { useDockSync } from './useDockSync'
import { workspaceTemplates } from './workspaceTemplates'

const auth = { user: { id: 'one', organization_id: 23 }, isAuthenticated: true }
vi.mock('@/platform/auth/auth', () => ({ useAuthStore: (select: (state: typeof auth) => unknown) => select(auth) }))

const store = useDockStore.getState
const lots = '/seed-bank/lots'
const label = 'Research Seed Lots'
const prefs = { maxPinned: 12, maxRecent: 6, compactMode: true, showLabels: true }
const pin = (id: string, path: string, text = id): DockItem => ({ id, path, label: text, icon: 'Package', isPinned: true })
const old = pin('seed-lots', '/seed-operations/lots', 'Seed Lots')
const before = pin('my-code', '/barcode?version=1#recent', 'My barcode')
const after = pin('custom', '/my-seedlots', 'Do not change')
const detail = '/A%2FB%20%25?germplasmDbId=abc#stock'
const saved = {
  pinnedItems: [before, old, after, pin('second', '/seedlots/registry')],
  recentItems: [
    { ...pin('detail', '/seedlots/registry' + detail), isPinned: false, lastVisited: '2026-12-10', visitCount: 6 },
    { ...pin('list', '/seedlots'), isPinned: false },
    { ...pin('registration', '/seedlots/new'), isPinned: false },
    { ...pin('keep', '/studies'), isPinned: false },
  ],
  preferences: prefs,
}
const expected = {
  pinnedItems: [before, { ...old, path: lots, label }, after],
  recentItems: [
    { ...saved.recentItems[0], path: lots + detail, label },
    { ...saved.recentItems[2], path: lots + '/new', label: 'Register seed lot' },
    saved.recentItems[3],
  ],
  preferences: prefs,
}

beforeEach(() => {
  useDockStore.setState(useDockStore.getInitialState(), true)
  localStorage.removeItem('bijmantra-dock')
})
afterEach(() => {
  vi.unstubAllGlobals()
  localStorage.removeItem('bijmantra-dock')
})

describe('personal dock compatibility', () => {
  it('offers the research list to curators and commercial destinations to Seed Manager', () => {
    store().applyRoleDefaults('seed_company')
    expect(store().pinnedItems.map(i => i.path)).toContain('/seed-operations/dashboard')
    expect(store().pinnedItems.map(i => i.path)).toContain('/seed-operations/warehouse')
    expect(store().pinnedItems.some(i => /seed-bank|seedlots|operations\/lots|inventory/.test(i.path))).toBe(false)
    store().resetToDefaults('genebank curator')
    expect(store().pinnedItems).toContainEqual(expect.objectContaining({ path: lots, label }))
    expect(store().pinnedItems.length).toBeLessThanOrEqual(store().preferences.maxPinned)
    const template = (id: string) => workspaceTemplates.find(item => item.id === 'template-' + id)?.pageIds
    expect(template('seed-manager')?.filter(id => ['seed-lots', 'seed-lots-inv', 'seed-inventory'].includes(id))).toEqual([])
    expect(template('genebank-curator')).toContain('seed-lots')
  })

  it('hydrates a pre-move saved dock once, preserving order, filters, counters and preferences', async () => {
    localStorage.setItem('bijmantra-dock', JSON.stringify({ state: saved, version: 0 }))
    await useDockStore.persist.rehydrate()
    store().applyRoleDefaults('seed_company')
    expect(store()).toMatchObject(expected)
    store().recordVisit(old)
    expect(store().recentItems).toEqual(expected.recentItems)
    store().unpinItem(old.path)
    store().pinItem(pin('detail', '/seedlots/A%2FB%20%25/edit?germplasmDbId=abc#stock'))
    expect(store().isPinned(lots + detail)).toBe(true)
    expect(store().recentItems).toEqual(expected.recentItems.slice(1))
    store().recordVisit(pin('filtered', '/seedlots/registry?germplasmDbId=abc#stock'))
    expect(store().recentItems[0]).toMatchObject({ label, path: lots + '?germplasmDbId=abc#stock' })
    await useDockStore.persist.rehydrate()
    expect(store().pinnedItems.map(i => i.path)).toEqual([before.path, after.path, lots + detail])
  })

  it('normalizes remote pins and recents on read and sends only the canonical paths on explicit sync', async () => {
    const fetch = vi.fn().mockImplementation(async () => Response.json({ status: 'ok', data: saved }))
    vi.stubGlobal('fetch', fetch)
    const client = new QueryClient()
    const { result } = renderHook(() => useDockSync(), {
      wrapper: ({ children }) => <QueryClientProvider client={client}>{children}</QueryClientProvider>,
    })
    await act(async () => { expect(await result.current.loadFromBackend()).toBe(true) })
    expect(store()).toMatchObject(expected)
    expect(fetch).toHaveBeenCalledTimes(1)
    await act(async () => { expect(await result.current.syncToBackend()).toBe(true) })
    const [, req] = fetch.mock.calls[1]
    expect(req.method).toBe('PUT')
    expect(JSON.parse(req.body)).toEqual(expected)
    client.clear()
  })

  it('distinguishes an old Seed Company default from a deliberately saved personal pin', async () => {
    const defaults = [before, old, pin('legacy', '/inventory'), after]
    vi.stubGlobal('fetch', vi.fn(async () => Response.json({
      data: { items: defaults, pinnedItems: defaults, recentItems: [], preferences: prefs },
    })))
    const client = new QueryClient()
    const { result } = renderHook(() => useDockSync(), {
      wrapper: ({ children }) => <QueryClientProvider client={client}>{children}</QueryClientProvider>,
    })
    expect(await result.current.getRoleDefaults('seed_company')).toEqual([before, after])
    await act(async () => { expect(await result.current.resetToDefaults('seed_company')).toBe(true) })
    expect(store().pinnedItems).toEqual([before, after])
    expect(store().preferences).toEqual(prefs)
    client.clear()
  })

  it('keeps saved legacy inventory paths distinct and identifies their source', () => {
    store().pinItem(pin('old', '/inventory', 'Inventory'))
    store().recordVisit(pin('recent', '/seed-bank/inventory', 'Inventory'))
    expect(store().pinnedItems.at(-1)).toMatchObject({ label: 'Legacy Seed Bank Inventory', path: '/inventory' })
    expect(store().recentItems[0]).toMatchObject({ label: 'Legacy Seed Bank Inventory', path: '/seed-bank/inventory' })
  })
})
