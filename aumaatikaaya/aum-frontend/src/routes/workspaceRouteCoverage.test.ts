import { describe, expect, it } from 'vitest'

import { createAppRoutes } from '@/app/routing'
import { flattenRoutePaths } from '@/app/routing/routeTree'
import { workspaceModules } from '@/platform/workspace/workspaces'

function isStaticWorkspaceRoute(route: string): boolean {
  return !route.includes(':')
}

describe('Workspace route coverage', () => {
  const appRouteSet = flattenRoutePaths(createAppRoutes())

  it('covers all static workspace module page routes', () => {
    const workspaceRoutes = new Set<string>()

    for (const module of workspaceModules) {
      for (const page of module.pages) {
        if (isStaticWorkspaceRoute(page.route)) {
          workspaceRoutes.add(page.route)
        }
      }
    }

    const missing = [...workspaceRoutes].filter((route) => !appRouteSet.has(route))

    expect(missing).toEqual([])
  })
})
