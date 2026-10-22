import { describe, expect, it } from 'vitest'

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
      '/seed-operations',
      '/seed-operations/samples',
      '/seed-operations/quality-gate',
      '/seed-operations/lots',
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
