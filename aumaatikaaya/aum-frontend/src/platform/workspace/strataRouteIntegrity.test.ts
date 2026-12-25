import { describe, expect, it } from 'vitest';
import type { RouteObject } from 'react-router-dom';

import { createAppRoutes } from '@/app/routing';
import { defaultDocksByRole } from './dockStore';
import { collectRoutePaths, isPathAvailable, normalizeAvailabilityPath } from './routeAvailability';
import { getNavigableDivisions } from './divisions';

function collectRouteRegistrations(routes: RouteObject[], parentPath = ''): string[] {
  return routes.flatMap((route) => {
    const fullPath = typeof route.path === 'string' && route.path.length > 0
      ? normalizeAvailabilityPath(
          route.path.startsWith('/') ? route.path : `${parentPath}/${route.path}`,
        )
      : parentPath;
    return [
      ...(typeof route.path === 'string' && route.path.length > 0 ? [fullPath] : []),
      ...(route.children ? collectRouteRegistrations(route.children, fullPath) : []),
    ];
  });
}

describe('STRATA route integrity', () => {
  it('registers each route pattern only once', () => {
    const registrations = collectRouteRegistrations(createAppRoutes());
    const counts = new Map<string, number>();
    registrations.forEach((path) => counts.set(path, (counts.get(path) ?? 0) + 1));
    const duplicates = [...counts].filter(([, count]) => count > 1).map(([path]) => path);

    expect(duplicates).toEqual([]);
  });

  it('mounts each research lot screen once with no edit or alternate catalogue', () => {
    const mounted = collectRouteRegistrations(createAppRoutes()).filter(path => path.startsWith('/seed-bank/lots'));
    expect(mounted.sort()).toEqual(['/seed-bank/lots', '/seed-bank/lots/:lotId', '/seed-bank/lots/new']);
  });

  it('registers every division destination in the app router', () => {
    const availablePaths = collectRoutePaths(createAppRoutes());
    const destinations = getNavigableDivisions().flatMap((division) =>
      (division.sections ?? []).flatMap((section) => {
        const entries = section.items?.length ? section.items : [section];
        return entries.map((entry) => ({
          label: `${division.name} / ${section.name} / ${entry.name}`,
          path: entry.isAbsolute ? entry.route : `${division.route}${entry.route}`,
          status: division.status,
        }));
      }),
    );
    const unregistered = destinations.filter(({ path, status }) =>
      status === 'active' && !isPathAvailable(path, availablePaths),
    );

    expect(unregistered).toEqual([]);
  });

  it('shows each destination under one owning division only', () => {
    const destinations = getNavigableDivisions().flatMap((division) =>
      (division.sections ?? []).flatMap((section) => {
        const entries = section.items?.length ? section.items : [section];
        return entries.map((entry) => ({
          label: `${division.name} / ${section.name} / ${entry.name}`,
          path: entry.isAbsolute ? entry.route : `${division.route}${entry.route}`,
        }));
      }),
    );
    const pathCounts = new Map<string, number>();
    destinations.forEach(({ path }) => pathCounts.set(path, (pathCounts.get(path) ?? 0) + 1));
    const repeatedPaths = [...pathCounts].filter(([, count]) => count > 1).map(([path]) => path);

    expect(repeatedPaths).toEqual([]);
  });

  it('registers every role-based Quick Access destination', () => {
    const availablePaths = collectRoutePaths(createAppRoutes());
    const unregistered = Object.entries(defaultDocksByRole).flatMap(([role, items]) =>
      items
        .filter((item) => !isPathAvailable(item.path, availablePaths))
        .map((item) => ({ role, label: item.label, path: item.path })),
    );

    expect(unregistered).toEqual([]);
  });
});