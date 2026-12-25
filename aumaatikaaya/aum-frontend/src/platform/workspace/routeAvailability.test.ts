import { describe, expect, it } from 'vitest';

import {
  collectRoutePaths,
  isPathAvailable,
  partitionByAvailability,
} from './routeAvailability';

describe('routeAvailability', () => {
  it('matches exact paths and ignores query/hash/trailing slash', () => {
    const paths = new Set(['/programs', '/trials']);
    expect(isPathAvailable('/programs', paths)).toBe(true);
    expect(isPathAvailable('/programs/', paths)).toBe(true);
    expect(isPathAvailable('/programs?x=1', paths)).toBe(true);
    expect(isPathAvailable('/missing', paths)).toBe(false);
  });

  it('matches param patterns without over-matching the root', () => {
    const paths = new Set(['/programs/:programDbId', '/trials']);
    expect(isPathAvailable('/programs/123', paths)).toBe(true);
    expect(isPathAvailable('/programs', paths)).toBe(false);
    expect(isPathAvailable('/', paths)).toBe(false);
  });

  it('collects nested route paths', () => {
    const paths = collectRoutePaths([
      { path: '/seed-bank', children: [{ path: 'vault' }, { path: '/accessions' }] },
      { children: [{ path: '/dashboard' }] },
      { path: '/programs/:programDbId' },
    ]);
    expect(paths.has('/seed-bank')).toBe(true);
    expect(paths.has('/seed-bank/vault')).toBe(true);
    expect(paths.has('/accessions')).toBe(true);
    expect(paths.has('/dashboard')).toBe(true);
    expect(paths.has('/programs/:programDbId')).toBe(true);
    expect(isPathAvailable('/seed-bank/vault', paths)).toBe(true);
  });

  it('partitions working entries above roadmap entries', () => {
    const paths = new Set(['/dashboard']);
    const { available, roadmap } = partitionByAvailability(
      [{ id: 'a', path: '/dashboard' }, { id: 'b', path: '/market-economics' }],
      (e) => e.path,
      paths,
    );
    expect(available.map((e) => e.id)).toEqual(['a']);
    expect(roadmap.map((e) => e.id)).toEqual(['b']);
  });
});
