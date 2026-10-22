/**
 * Platform Workspace — Route Availability (STRATA truth source)
 * Ownership: platform/workspace
 *
 * System rule: the router is the truth, the menu is the projection.
 * A STRATA entry is "Available now" iff its resolved path matches a
 * registered route (param-aware: `/programs/:id` satisfies `/programs/x`
 * and the base `/programs` satisfies itself). Everything else is Roadmap
 * and must never navigate to a dead path.
 *
 * This module is intentionally pure (no app/routing imports) so tests and
 * any shell surface can use it. The wiring to `createAppRoutes()` lives in
 * the consumer (MahasarthiStrata) to avoid a platform -> app layer cycle.
 */

import type { RouteObject } from 'react-router-dom';

export function normalizeAvailabilityPath(path: string): string {
  if (!path) return '/';
  const withoutQuery = path.split(/[?#]/)[0];
  if (withoutQuery === '' || withoutQuery === '/') return '/';
  return withoutQuery.endsWith('/') && withoutQuery.length > 1
    ? withoutQuery.slice(0, -1)
    : withoutQuery;
}

function routePatternToRegExp(pattern: string): RegExp | null {
  try {
    const normalized = normalizeAvailabilityPath(pattern);
    // Escape regex chars except :param and * wildcards
    let out = '';
    for (let i = 0; i < normalized.length; i++) {
      const ch = normalized[i];
      if (ch === '*') {
        out += '.*';
      } else if (ch === ':') {
        // consume param name, emit single-segment matcher
        let j = i + 1;
        while (j < normalized.length && /[A-Za-z0-9_]/.test(normalized[j])) j++;
        out += '[^/]+';
        i = j - 1;
      } else if ('\\^$+?.()|[]{}'.includes(ch)) {
        out += `\\${ch}`;
      } else {
        out += ch;
      }
    }
    return new RegExp(`^${out}$`);
  } catch {
    return null;
  }
}

/** Flatten nested RouteObjects into full paths, inheriting pathless layouts. */
export function collectRoutePaths(routes: RouteObject[]): Set<string> {
  const paths = new Set<string>();
  const visit = (list: RouteObject[] | undefined, parentPath = '') => {
    if (!list) return;
    for (const r of list) {
      const fullPath = typeof r.path === 'string' && r.path.length > 0
        ? normalizeAvailabilityPath(
            r.path.startsWith('/')
              ? r.path
              : `${parentPath}/${r.path}`,
          )
        : parentPath;
      if (typeof r.path === 'string' && r.path.length > 0) {
        paths.add(fullPath);
      }
      visit(r.children, fullPath);
    }
  };
  visit(routes);
  return paths;
}

/**
 * True when `path` resolves to a registered route.
 * Exact match wins; otherwise param patterns (`:id`) and wildcards match.
 * The root `/` never marks arbitrary paths available — only exact/pattern hits.
 */
export function isPathAvailable(path: string | undefined, availablePaths: Set<string> | string[]): boolean {
  if (!path) return false;
  const target = normalizeAvailabilityPath(path);
  const set = availablePaths instanceof Set ? availablePaths : new Set(availablePaths);
  if (set.has(target)) return true;
  for (const pattern of set) {
    if (!pattern.includes(':') && !pattern.includes('*')) continue;
    const rx = routePatternToRegExp(pattern);
    if (rx && rx.test(target)) return true;
  }
  return false;
}

/** Partition helper: working entries first, roadmap entries after the divider. */
export function partitionByAvailability<T>(
  entries: T[],
  resolvePath: (entry: T) => string | undefined,
  availablePaths: Set<string> | string[],
): { available: T[]; roadmap: T[] } {
  const available: T[] = [];
  const roadmap: T[] = [];
  for (const entry of entries) {
    (isPathAvailable(resolvePath(entry), availablePaths) ? available : roadmap).push(entry);
  }
  return { available, roadmap };
}
