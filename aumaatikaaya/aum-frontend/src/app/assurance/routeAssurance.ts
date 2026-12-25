import { matchRoutes, type RouteObject } from 'react-router-dom'
import { resolveRoutePath } from '@/app/routing/routeTree'

export function assuranceRoutePattern(routes: RouteObject[], pathname: string): string {
  const matches = matchRoutes(routes, pathname)
  if (!matches) return pathname
  const pattern = matches.reduce((base, match) => resolveRoutePath(base, match.route.path), '')
  return pattern.includes('*') ? pathname : pattern
}
