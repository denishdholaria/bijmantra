/**
 * The dev-time response for an API path that no Rust cell owns.
 *
 * Ownership: frontend dev server wiring
 *
 * The proxy table deliberately claims only implemented resources; every other
 * `/api/v2` path falls back to the legacy Python prototype. When that prototype
 * is not running, a bare 502 hides a capability gap behind an unreachable
 * retired backend — it reads as a server fault instead of the ownership
 * decision it actually is. Naming the path and listing what is owned turns it
 * into an actionable signal.
 *
 * Pure and framework-free so the contract can be tested directly.
 */

export interface UnmappedApiResponse {
  status: number;
  body: string;
}

/** Whether a request is an API call this rule is allowed to speak for. */
export function isUnmappedApiPath(url: string | undefined): boolean {
  return Boolean(url?.startsWith('/api/v2'));
}

export function unmappedApiResponse(
  url: string,
  legacyTarget: string,
  ownedPrefixes: string[],
): UnmappedApiResponse {
  return {
    status: 502,
    body: JSON.stringify({
      error: {
        code: 'no_cell_owns_path',
        message: `No Rust cell owns ${url}. The legacy prototype target ${legacyTarget} is not running.`,
        path: url,
        ownedPaths: ownedPrefixes,
      },
    }),
  };
}

/** One line naming the gap, for the dev server log. */
export function unmappedApiLogLine(
  method: string,
  url: string,
  legacyTarget: string,
  reason: string,
  ownedPrefixes: string[],
): string {
  return (
    `[api-proxy] ${method} ${url} has no owning Rust cell ` +
    `(legacy target ${legacyTarget} unreachable: ${reason}). ` +
    `Owned paths: ${ownedPrefixes.join(', ')}`
  );
}
