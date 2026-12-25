import { describe, expect, it } from 'vitest'
import browserRoutes from '../../e2e/all_routes.json'
import visualRoutes from '../../e2e/tests/visual/routes.json'

import {
  createAppRoutes,
  getPlantSciencesRelease01Routes,
  PLANT_SCIENCES_RELEASE_0_1_PATHS,
} from '@/app/routing'
import { flattenRoutePaths } from '@/app/routing/routeTree'
import { divisions } from '@/platform/workspace/divisions'
import { futureDivisions } from '@/platform/workspace/futureDivisions'

function getRegistryRoutes(): Array<{ divisionId: string; path: string }> {
  const routes: Array<{ divisionId: string; path: string }> = []

  for (const division of divisions) {
    if (!division.sections) continue

    for (const section of division.sections) {
      const sectionPath = section.isAbsolute ? section.route : `${division.route}${section.route}`
      routes.push({ divisionId: division.id, path: sectionPath })

      if (section.items) {
        for (const item of section.items) {
          const itemPath = item.isAbsolute ? item.route : `${division.route}${item.route}`
          routes.push({ divisionId: division.id, path: itemPath })
        }
      }
    }
  }

  return routes
}

describe('Route accessibility smoke checks', () => {
  const appRouteSet = flattenRoutePaths(createAppRoutes())

  it('uses mounted Seed Bank and commercial paths in browser inventories and keeps bookmarks out of visual navigation', () => {
    for (const path of ['/seed-bank/lots', '/seed-bank/lots/new', '/seed-bank/inventory',
      '/seed-operations/dashboard', '/seed-operations/warehouse', '/seed-operations/alerts']) {
      expect(appRouteSet.has(path), path).toBe(true)
      expect(browserRoutes).toContain(path)
      expect(visualRoutes).toContain(path)
    }
    expect(browserRoutes).toContain('/seed-bank/lots/1')
    for (const bookmark of ['/seedlots', '/seedlots/registry', '/seedlots/registry/1',
      '/seedlots/new', '/seedlots/1', '/seedlots/1/edit', '/seed-operations/lots']) {
      expect(browserRoutes).toContain(bookmark)
      expect(visualRoutes).not.toContain(bookmark)
    }
    expect(visualRoutes.some(path => path.startsWith('/seed-ops/'))).toBe(false)
  })

  it('keeps unmounted registry routes limited to explicitly future divisions', () => {
    const futureDivisionIds = new Set(futureDivisions.map((division) => division.id))
    const missing = getRegistryRoutes().filter(({ path }) => !appRouteSet.has(path))
    const undeclaredFutureRoutes = missing.filter(({ divisionId }) => !futureDivisionIds.has(divisionId))

    expect(undeclaredFutureRoutes).toEqual([])
  })

  it('resolves the finite Plant Sciences Release 0.1 inventory against mounted routes', () => {
    const releaseRoutes = getPlantSciencesRelease01Routes()

    expect(new Set(PLANT_SCIENCES_RELEASE_0_1_PATHS).size).toBe(22)
    expect(releaseRoutes.map((route) => route.path)).toEqual([...PLANT_SCIENCES_RELEASE_0_1_PATHS])
  })

  it('includes high-risk navigation routes', () => {
    const critical = [
      '/plannedcrosses',
      '/crossingprojects',
      '/crossingplanner',
      '/dashboard',
      '/seed-operations',
      '/seed-operations/dashboard',
      '/seed-operations/warehouse',
      '/seed-operations/alerts',
      '/inventory',
      '/seed-bank/inventory',
      '/seed-operations/samples',
      '/seed-operations/quality-gate',
      '/seed-operations/lots',
      '/seed-bank/lots',
      '/seed-bank/lots/new',
      '/seed-bank/lots/:lotId',
      '/seedlots',
      '/seedlots/registry',
      '/seedlots/registry/:lotId',
      '/seedlots/new',
      '/seedlots/:id',
      '/seedlots/:id/edit',
      '/knowledge-graph',
      '/knowledge/research-assets',
      '/data/federated-assets',
      '/knowledge/training',
      '/knowledge/forums',
      '/performance-ranking',
      '/spatial-analysis',
    ]

    for (const path of critical) {
      expect(appRouteSet.has(path), `missing critical route: ${path}`).toBe(true)
    }
  })
})

it('keeps commercial and role dashboard shortcuts independent of legacy inventory and research clients', () => {
  const sources = import.meta.glob<string>([
    '../capabilities/administration/ui/pages/*Dashboard.tsx',
    '../capabilities/seed-operations/ui/pages/{Dashboard,StockAlerts,Warehouse}.tsx',
  ], { query: '?raw', import: 'default', eager: true })
  expect(Object.keys(sources)).toContain('../capabilities/seed-operations/ui/pages/Dashboard.tsx')
  for (const [file, source] of Object.entries(sources)) {
    expect(source, file).not.toMatch(/\b(?:inventoryService|seedLotService)\b|['"]\/(?:inventory|seed-bank\/inventory|seedlots|seed-operations\/lots)['"]/)
  }
})
