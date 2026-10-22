import { writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { JSDOM } from 'jsdom';
import { createServer } from 'vite';

const frontendRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const dom = new JSDOM('<!doctype html><html><body></body></html>', {
  url: 'http://localhost',
  pretendToBeVisual: true,
});

for (const [name, value] of Object.entries({
  window: dom.window,
  document: dom.window.document,
  localStorage: dom.window.localStorage,
  sessionStorage: dom.window.sessionStorage,
  HTMLElement: dom.window.HTMLElement,
  Element: dom.window.Element,
  Node: dom.window.Node,
  MutationObserver: dom.window.MutationObserver,
  requestAnimationFrame: dom.window.requestAnimationFrame.bind(dom.window),
  cancelAnimationFrame: dom.window.cancelAnimationFrame.bind(dom.window),
})) {
  Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
}

const server = await createServer({
  root: frontendRoot,
  configFile: resolve(frontendRoot, 'vite.config.ts'),
  server: { middlewareMode: true },
  appType: 'custom',
});

try {
  const routing = await server.ssrLoadModule('/src/app/routing/index.tsx');
  const workspace = await server.ssrLoadModule('/src/platform/workspace/divisions.ts');
  const dockStore = await server.ssrLoadModule('/src/platform/workspace/dockStore.ts');
  const futureCatalog = await server.ssrLoadModule('/src/platform/workspace/futureDivisions.ts');
  const availability = await server.ssrLoadModule('/src/platform/workspace/routeAvailability.ts');
  const appRoutes = routing.createAppRoutes();
  const collectRouteEntries = (routes, parentPath = '') => routes.flatMap((route) => {
    const fullPath = typeof route.path === 'string' && route.path.length > 0
      ? availability.normalizeAvailabilityPath(
          route.path.startsWith('/') ? route.path : `${parentPath}/${route.path}`,
        )
      : parentPath;
    const elementType = route.element?.type;
    const elementKind = elementType?.displayName || elementType?.name || 'component';
    return [
      ...(typeof route.path === 'string' && route.path.length > 0
        ? [{ path: fullPath, elementKind }]
        : []),
      ...(route.children ? collectRouteEntries(route.children, fullPath) : []),
    ];
  });
  const routeEntries = collectRouteEntries(appRoutes);
  const routePaths = [...availability.collectRoutePaths(appRoutes)].sort();
  const visibleDivisions = workspace.getNavigableDivisions();
  const activeDestinations = visibleDivisions.flatMap((division) =>
    (division.sections ?? []).flatMap((section) => {
      const entries = section.items?.length ? section.items : [section];
      return entries.map((entry) => {
        const path = entry.isAbsolute ? entry.route : `${division.route}${entry.route}`;
        const routeRegistered = availability.isPathAvailable(path, routePaths);
        return {
          division: division.name,
          section: section.name,
          label: entry.name,
          path,
          depth: section.items?.length ? 3 : 2,
          menuStatus: !routeRegistered
            ? 'roadmap-disabled'
            : division.status === 'preview'
              ? 'preview'
              : 'available',
          routeStatus: routeRegistered ? 'registered' : 'planned',
        };
      });
    }),
  );
  const previewDestinations = futureCatalog.futureDivisions.flatMap((division) => {
    if (
      visibleDivisions.some((visibleDivision) => visibleDivision.id === division.id) ||
      !availability.isPathAvailable(division.route, routePaths)
    ) return [];
    return [{
      division: division.name,
      section: 'Roadmap Preview',
      label: division.name,
      path: division.route,
      depth: 1,
      menuStatus: 'preview',
      routeStatus: 'registered',
    }];
  });
  const strataDestinations = [...activeDestinations, ...previewDestinations]
    .sort((left, right) => left.path.localeCompare(right.path) || left.label.localeCompare(right.label));
  const destinationsByPath = new Map();
  for (const entry of strataDestinations) {
    const entries = destinationsByPath.get(entry.path) ?? [];
    entries.push(entry);
    destinationsByPath.set(entry.path, entries);
  }
  const duplicateStrataDestinations = [...destinationsByPath]
    .filter(([, entries]) => entries.length > 1)
    .map(([path, entries]) => ({
      path,
      appearances: entries.map(({ division, section, label }) => ({ division, section, label })),
      reviewStatus: 'review-navigation-placement',
    }))
    .sort((left, right) => left.path.localeCompare(right.path));
  const visibleOwnersByPath = new Map();
  for (const entry of strataDestinations) {
    const owners = visibleOwnersByPath.get(entry.path) ?? [];
    owners.push({ division: entry.division, section: entry.section, label: entry.label });
    visibleOwnersByPath.set(entry.path, owners);
  }
  const omittedAggregateDivisions = workspace.NAVIGATION_AGGREGATE_DIVISION_IDS.flatMap((id) => {
    const division = workspace.getDivision(id);
    if (!division) return [];
    const copiedDestinations = (division.sections ?? []).flatMap((section) => {
      const entries = section.items?.length ? section.items : [section];
      return entries.map((entry) => {
        const path = entry.isAbsolute ? entry.route : `${division.route}${entry.route}`;
        return {
          section: section.name,
          label: entry.name,
          path,
          canonicalOwners: visibleOwnersByPath.get(path) ?? [],
        };
      });
    });
    return [{ id, division: division.name, copiedDestinations }];
  });
  const navigatedPaths = new Set(strataDestinations.map((entry) => entry.path));
  const routeOnlyPaths = routePaths.filter((path) => !navigatedPaths.has(path));
  const clickableStrataDestinations = strataDestinations.filter(
    (entry) => entry.menuStatus === 'available' || entry.menuStatus === 'preview',
  );
  const disabledRoadmapDestinations = strataDestinations.filter(
    (entry) => entry.menuStatus === 'roadmap-disabled',
  );
  const reviewCandidates = strataDestinations.filter((entry) => entry.menuStatus === 'needs-review');
  const quickAccessDefaults = Object.entries(dockStore.defaultDocksByRole).flatMap(([role, items]) =>
    items.map((item) => ({
      role,
      label: item.label,
      path: item.path,
      routeStatus: availability.isPathAvailable(item.path, routePaths)
        ? 'registered'
        : 'needs-review',
    })),
  ).sort((left, right) => left.role.localeCompare(right.role) || left.path.localeCompare(right.path));
  const quickAccessReviewCandidates = quickAccessDefaults.filter(
    (entry) => entry.routeStatus === 'needs-review',
  );
  const roadmapDivisions = futureCatalog.futureDivisions.map((division) => ({
    strataPresentation: availability.isPathAvailable(division.route, routePaths)
      ? 'preview-link'
      : 'disabled-roadmap',
    division: division.name,
    id: division.id,
    path: division.route,
    tier: division.tier,
    timeline: division.timeline,
    catalogStatus: division.status,
    routeStatus: availability.isPathAvailable(division.route, routePaths)
      ? 'registered'
      : 'planned',
    reviewStatus: availability.isPathAvailable(division.route, routePaths)
      ? 'review-catalog-status'
      : 'none',
  }));
  const roadmapReferences = futureCatalog.futureDivisions.flatMap((division) =>
    (division.sections ?? []).flatMap((section) => {
      const entries = section.items?.length ? section.items : [section];
      return entries.map((entry) => {
        const path = entry.isAbsolute ? entry.route : `${division.route}${entry.route}`;
        return {
          division: division.name,
          section: section.name,
          label: entry.name,
          path,
          routeStatus: availability.isPathAvailable(path, routePaths)
            ? 'registered'
            : 'planned',
          surface: visibleOwnersByPath.has(path) ? 'visible-menu' : 'catalog-only',
          canonicalOwners: visibleOwnersByPath.get(path) ?? [],
        };
      });
    }),
  ).sort((left, right) => left.path.localeCompare(right.path) || left.label.localeCompare(right.label));
  const roadmapDivisionsWithRoutes = roadmapDivisions.filter(
    (entry) => entry.routeStatus === 'registered',
  );
  const visibleDivisionIds = new Set(visibleDivisions.map((division) => division.id));
  const roadmapRouteConflicts = roadmapDivisionsWithRoutes.filter(
    (entry) => !visibleDivisionIds.has(entry.id),
  );
  const roadmapReferencesWithRoutes = roadmapReferences.filter(
    (entry) => entry.routeStatus === 'registered',
  );
  const registrationsByPath = new Map();
  for (const entry of routeEntries) {
    const registrations = registrationsByPath.get(entry.path) ?? [];
    registrations.push(entry);
    registrationsByPath.set(entry.path, registrations);
  }
  const duplicateRoutePatterns = [...registrationsByPath]
    .filter(([, entries]) => entries.length > 1)
    .map(([path, entries]) => ({
      path,
      registrations: entries.length,
      elementKinds: [...new Set(entries.map((entry) => entry.elementKind))].sort(),
      reviewStatus: 'review-before-removal',
      reviewReason: 'Check route ownership and capability-disable fallback before removing a duplicate registration.',
    }))
    .sort((left, right) => left.path.localeCompare(right.path));
  const redirectRouteEntries = routeEntries.filter((entry) => entry.elementKind === 'Navigate');
  const manifest = {
    generatedAt: new Date().toISOString(),
    generatedFrom: [
      'src/app/routing/index.tsx via createAppRoutes()',
      'src/platform/workspace/divisions.ts via getNavigableDivisions()',
    ],
    summary: {
      registeredRoutePatterns: routePaths.length,
      routeRegistrations: routeEntries.length,
      duplicateRoutePatterns: duplicateRoutePatterns.length,
      explicitRedirectRegistrations: redirectRouteEntries.length,
      visibleDivisions: visibleDivisions.length,
      routeBackedPreviewDestinations: strataDestinations.filter((entry) => entry.menuStatus === 'preview').length,
      additionalPreviewRootLinks: previewDestinations.length,
      excludedAggregateDivisions: omittedAggregateDivisions.length,
      excludedAggregateDestinationCopies: omittedAggregateDivisions.reduce(
        (count, division) => count + division.copiedDestinations.length,
        0,
      ),
      strataDestinations: strataDestinations.length,
      repeatedStrataPaths: duplicateStrataDestinations.length,
      repeatedStrataAppearances: duplicateStrataDestinations.reduce(
        (count, entry) => count + entry.appearances.length,
        0,
      ),
      clickableStrataDestinations: clickableStrataDestinations.length,
      disabledRoadmapDestinations: disabledRoadmapDestinations.length,
      registeredStrataDestinations: strataDestinations.filter(
        (entry) => entry.routeStatus === 'registered',
      ).length,
      strataDestinationsNeedingReview: reviewCandidates.length,
      strataDestinationsAtDepthTwo: strataDestinations.filter((entry) => entry.depth === 2).length,
      strataDestinationsAtDepthThree: strataDestinations.filter((entry) => entry.depth === 3).length,
      strataDestinationsAtDepthOne: strataDestinations.filter((entry) => entry.depth === 1).length,
      quickAccessDefaults: quickAccessDefaults.length,
      registeredQuickAccessDefaults: quickAccessDefaults.length - quickAccessReviewCandidates.length,
      quickAccessDefaultsNeedingReview: quickAccessReviewCandidates.length,
      roadmapDivisions: roadmapDivisions.length,
      roadmapDivisionsWithRegisteredRoutes: roadmapDivisionsWithRoutes.length,
      roadmapRouteConflicts: roadmapRouteConflicts.length,
      roadmapReferences: roadmapReferences.length,
      roadmapReferencesWithRegisteredRoutes: roadmapReferencesWithRoutes.length,
      routeOnlyPatterns: routeOnlyPaths.length,
    },
    interpretation: {
      routeOnlyPatterns: 'Registered routes not directly linked from STRATA; may be detail, action, alias, or utility routes and are not presumed dead.',
      dynamicPatterns: 'Paths containing :parameters or * are route templates, not literal URLs.',
      roadmapReferences: 'Catalog-only planned page references are not current STRATA destinations; route matches are review signals, not automatic promotion decisions.',
      duplicateRoutePatterns: 'Duplicate router registrations are review-before-removal candidates; ownership and capability-disable behavior must be checked first.',
      duplicateStrataDestinations: 'Repeated menu destinations across groups are review-navigation-placement candidates; they may be intentional cross-domain access points.',
    },
    navigationPolicy: {
      aggregateDivisionIds: [...workspace.NAVIGATION_AGGREGATE_DIVISION_IDS],
      rationale: 'Umbrella and legacy aggregates repeat pages owned by active capability divisions. They remain in the registry but are omitted from visible navigation.',
    },
    routes: routePaths,
    duplicateRoutePatterns,
    duplicateStrataDestinations,
    omittedAggregateDivisions,
    redirectRouteEntries,
    strataDestinations,
    quickAccessDefaults,
    roadmapDivisions,
    roadmapRouteReviewCandidates: roadmapRouteConflicts,
    roadmapReferences,
    routeOnlyPatterns: routeOnlyPaths,
    reviewCandidates,
    quickAccessReviewCandidates,
  };

  const outputPath = resolve(frontendRoot, 'route-manifest.json');
  await writeFile(outputPath, `${JSON.stringify(manifest, null, 2)}\n`);
  console.log(`Wrote ${outputPath}`);
  console.log(JSON.stringify(manifest.summary, null, 2));
} finally {
  await server.close();
  dom.window.close();
}