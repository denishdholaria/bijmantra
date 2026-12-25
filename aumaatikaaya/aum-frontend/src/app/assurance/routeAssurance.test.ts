import { describe, expect, it } from 'vitest'
import type { RouteObject } from 'react-router-dom'
import { assuranceRoutePattern } from './routeAssurance'

const routes: RouteObject[] = [
  { path: '/studies', children: [{ path: ':id', children: [{ path: 'edit' }, { index: true }] }, { path: 'new' }] },
  { path: '/variants/:id' },
  { path: '*' },
]

describe('assurance route identity', () => {
  it('follows active React Router precedence and nested patterns', () => {
    expect(assuranceRoutePattern(routes, '/studies/new')).toBe('/studies/new')
    expect(assuranceRoutePattern(routes, '/studies/example/edit/')).toBe('/studies/:id/edit')
    expect(assuranceRoutePattern(routes, '/studies/example')).toBe('/studies/:id')
    expect(assuranceRoutePattern(routes, '/VARIANTS/example')).toBe('/variants/:id')
  })

  it('keeps catch-all and unmatched paths unassessed', () => {
    expect(assuranceRoutePattern(routes, '/unknown')).toBe('/unknown')
    expect(assuranceRoutePattern([], '/unknown')).toBe('/unknown')
  })
})
