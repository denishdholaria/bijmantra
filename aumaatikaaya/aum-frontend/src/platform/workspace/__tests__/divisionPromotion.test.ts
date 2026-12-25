import { describe, expect, it } from 'vitest'
import { createAppRoutes } from '@/app/routing'

import { divisions } from '../divisions'
import { futureDivisions } from '../futureDivisions'
import { futureWorkspaces } from '../futureWorkspaces'
import { collectRoutePaths, isPathAvailable } from '../routeAvailability'

const promotedDivisionIds = [
  'crop-intelligence',
  'soil',
  'crop-protection',
] as const

describe('Promoted division registry integrity', () => {
  it('keeps promoted domains in the active division registry', () => {
    const availablePaths = collectRoutePaths(createAppRoutes())

    for (const id of promotedDivisionIds) {
      const division = divisions.find((entry) => entry.id === id)

      expect(division, `missing promoted division: ${id}`).toBeDefined()
      expect(division?.status).toMatch(/active|preview/)
      const routes = [
        division!.route,
        ...(division!.sections ?? []).flatMap((section) => [
          section.isAbsolute ? section.route : `${division!.route}${section.route}`,
          ...(section.items ?? []).map((item) =>
            item.isAbsolute ? item.route : `${division!.route}${item.route}`,
          ),
        ]),
      ];
      expect(
        routes.some((route) => isPathAvailable(route, availablePaths)),
        `missing registered route for promoted division: ${id}`,
      ).toBe(true)
    }
  })

  it('removes promoted domains from future-only registries', () => {
    for (const id of promotedDivisionIds) {
      expect(futureDivisions.some((entry) => entry.id === id), `future division still exported: ${id}`).toBe(false)
      expect(futureWorkspaces.some((entry) => entry.id === id), `future workspace still exported: ${id}`).toBe(false)
    }
  })
})
