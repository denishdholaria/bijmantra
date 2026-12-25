import type { ReactElement } from 'react'
import { describe, expect, it } from 'vitest'

import { LEGACY_REEVU_ROUTE } from '@/platform/ai-runtime/legacyReevu'

// D5-reevu: retargeted from legacy ./ai barrel (empty) to canonical capability routes
import { aiRoutes } from '@/capabilities/ai/routes'

function getRoute(path: string) {
  return aiRoutes.find((route) => route.path === path)
}

function getElementProps(path: string) {
  return (getRoute(path)?.element as ReactElement | undefined)?.props ?? null
}

describe('AI routes', () => {
  it('keeps REEVU routes and redirects the legacy entry route', () => {
    expect(getRoute('/reevu')).toBeDefined()
    expect(getRoute(LEGACY_REEVU_ROUTE)).toBeDefined()
    expect(getElementProps(LEGACY_REEVU_ROUTE)).toMatchObject({ to: '/reevu', replace: true })
    expect(getRoute('/reevu/cases')).toBeDefined()
    expect(getRoute('/reevu/cases/:caseId')).toBeDefined()
  })

  it('does not register duplicate AI route paths', () => {
    const staticPaths = aiRoutes
      .map(route => route.path)
      .filter((path): path is string => typeof path === 'string')

    expect(new Set(staticPaths).size).toBe(staticPaths.length)
  })

  it('redirects legacy aliases to the canonical /reevu route', () => {
    expect(getElementProps(LEGACY_REEVU_ROUTE)).toMatchObject({ to: '/reevu', replace: true })
    expect(getElementProps('/reeva')).toMatchObject({ to: '/reevu', replace: true })
    expect(getElementProps('/ai-assistant')).toMatchObject({ to: '/ai/assistant', replace: true })
  })
})
