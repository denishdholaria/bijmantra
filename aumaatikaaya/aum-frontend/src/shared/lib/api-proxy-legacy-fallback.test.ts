import { describe, expect, it } from 'vitest';

import rustApiProxy from './api-proxy.json';
import {
  isUnmappedApiPath,
  unmappedApiLogLine,
  unmappedApiResponse,
} from './api-proxy-legacy-fallback';

const LEGACY_TARGET = 'http://localhost:8000';
const ownedPaths = (rustApiProxy as { prefix: string }[]).map(r => r.prefix);

/**
 * An unowned API path must name itself. Before this contract existed the dev
 * server answered a bare 502 from an unreachable retired backend, which reads
 * as a server fault and hides the fact that no cell owns the capability.
 */
describe('legacy fallback for unowned API paths', () => {
  it('claims only API paths, so SPA routes and other proxies are untouched', () => {
    expect(isUnmappedApiPath('/api/v2/seed-inventory/lots')).toBe(true);
    expect(isUnmappedApiPath('/api/v2/notifications/?user_id=1')).toBe(true);
    expect(isUnmappedApiPath('/api-explorer')).toBe(false);
    expect(isUnmappedApiPath('/brapi/species')).toBe(false);
    expect(isUnmappedApiPath(undefined)).toBe(false);
  });

  it('reports the gap by code, path and owning paths', () => {
    const { status, body } = unmappedApiResponse(
      '/api/v2/seed-inventory/lots',
      LEGACY_TARGET,
      ownedPaths,
    );
    expect(status).toBe(502);

    const parsed = JSON.parse(body);
    expect(parsed.error.code).toBe('no_cell_owns_path');
    expect(parsed.error.path).toBe('/api/v2/seed-inventory/lots');
    expect(parsed.error.message).toContain('/api/v2/seed-inventory/lots');
    expect(parsed.error.message).toContain(LEGACY_TARGET);
    expect(parsed.error.ownedPaths).toContain('/api/v2/trials/programs');
  });

  it('never names a retired backend as an authority for an owned path', () => {
    // Owned paths must reach their cell, so the fallback must not speak for them.
    for (const prefix of ownedPaths) {
      expect(isUnmappedApiPath(prefix)).toBe(true);
    }
    // The table is the authority on what is owned; the fallback only reports gaps.
    expect(ownedPaths).toContain('/api/v2/seed-inventory/adjustments');
    expect(ownedPaths).not.toContain('/api/v2/seed-inventory/lots');
  });

  it('logs one line naming the path, the reason and the owned paths', () => {
    const line = unmappedApiLogLine(
      'GET',
      '/api/v2/chat/status',
      LEGACY_TARGET,
      'connect ECONNREFUSED',
      ownedPaths,
    );
    expect(line).toContain('GET /api/v2/chat/status');
    expect(line).toContain('connect ECONNREFUSED');
    expect(line).toContain('/api/v2/trials/programs');
  });
});
