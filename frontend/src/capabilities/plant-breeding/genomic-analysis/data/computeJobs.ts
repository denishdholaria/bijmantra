import { generateUuid7 } from '@/shared/lib/uuid';

import { authBearerHeader } from '@/platform/auth/current-token';

/**
 * Frozen compute-cell contract client (OpenAPI `compute-v1.json`).
 *
 * Purpose: the only scientific-computation path this capability uses. It
 * speaks the Rust compute boundary exactly — POST /api/v2/compute/jobs with
 * a method-vocabulary dispatch (thermal-time methods take GDD fields,
 * scientific methods take validated `inputs` JSON with `kind` equal to
 * method), and reads jobs back by code. The kernel runs server-side at
 * registration; the browser never executes authoritative science here.
 *
 * Result payloads follow the kernel struct shapes (snake_case keys); the
 * envelope is the boundary's camelCase. Resource budgets are enforced
 * server-side (genotype/trait cells, LD observations, PCA dims, sequence
 * and motif lengths); budget denials surface as `invalid_input` with the
 * stable denial envelope — callers should translate those into
 * reduce-your-dataset guidance, not retries.
 *
 * Non-responsibilities: no WASM, no legacy api-client, no cache ownership
 * (TanStack Query owns cache state in the organ).
 */

export type ComputeMethod =
  | 'grm-vanraden1'
  | 'gblup'
  | 'diversity'
  | 'fst'
  | 'pca'
  | 'selection-rank'
  | 'ld-pair'
  | 'ld-matrix'
  | 'align-global'
  | 'align-local'
  | 'motif-scan';

export interface ScientificJob {
  publicId: string;
  code: string;
  method: string;
  kernelVersion: string;
  inputsDigest: string;
  inputs: Record<string, unknown>;
  result: Record<string, unknown>;
  sourceRefs: string[];
  assumptions: string;
  tolerance: string;
  replayed: boolean;
}

export interface ComputeJobList {
  data: ScientificJob[];
  pagination: {
    page: number;
    pageSize: number;
    total: number;
  };
}

export interface ComputeApiErrorBody {
  success: false;
  error: {
    code: string;
    message: string;
  };
}

export class ComputeJobError extends Error {
  readonly code: string;
  readonly status: number;

  constructor(code: string, message: string, status: number) {
    super(message);
    this.name = 'ComputeJobError';
    this.code = code;
    this.status = status;
  }
}

const JOBS_URL = '/api/v2/compute/jobs';

function devIdentityHeaders(): Record<string, string> {
  const tenant = import.meta.env.VITE_DEV_TENANT_ID as string | undefined;
  const actor = import.meta.env.VITE_DEV_ACTOR_ID as string | undefined;
  if (tenant && actor) {
    return { 'x-tenant-id': tenant, 'x-actor-id': actor };
  }
  return {};
}

async function request<T>(url: string, init: RequestInit): Promise<T> {
  const headers: Record<string, string> = {
    accept: 'application/json',
    ...devIdentityHeaders(),
    ...(init.headers as Record<string, string> | undefined),
  };
  const authorization = authBearerHeader();
  if (authorization) {
    headers.authorization = authorization;
  }

  const response = await fetch(url, { ...init, headers });
  if (!response.ok) {
    const body = (await response.json().catch(() => null)) as ComputeApiErrorBody | null;
    const code = body?.error?.code ?? 'transport_error';
    const message = body?.error?.message ?? `HTTP ${response.status}`;
    throw new ComputeJobError(code, message, response.status);
  }
  return (await response.json()) as T;
}

/** Canonical JSON encoding: object keys sorted recursively. */
function stableStringify(value: unknown): string {
  if (value === null || typeof value !== 'object') {
    return JSON.stringify(value) ?? 'null';
  }
  if (Array.isArray(value)) {
    return `[${value.map(stableStringify).join(',')}]`;
  }
  const entries = Object.entries(value as Record<string, unknown>)
    .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    .map(([k, v]) => `${JSON.stringify(k)}:${stableStringify(v)}`);
  return `{${entries.join(',')}}`;
}

/** cyrb53 hash, hex-encoded. Sync so identity derives inline at submit. */
function contentHash16(text: string): string {
  let h1 = 0xdeadbeef;
  let h2 = 0x41c6ce57;
  for (let i = 0; i < text.length; i++) {
    const ch = text.charCodeAt(i);
    h1 = Math.imul(h1 ^ ch, 2654435761);
    h2 = Math.imul(h2 ^ ch, 1597334677);
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909);
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909);
  return (h2 >>> 0).toString(16).padStart(8, '0') + (h1 >>> 0).toString(16).padStart(8, '0');
}

/**
 * Deterministic identity for one user intent: same method + same inputs
 * always yield the same code and idempotency key, so a retry after
 * transport failure replays instead of appending a duplicate job. No
 * caller or global state is required. Callers with curator-assigned codes
 * (or their own retry keys) pass them explicitly to override.
 */
function intentIdentity(method: ComputeMethod, inputs: Record<string, unknown>): {
  code: string;
  idempotencyKey: string;
} {
  const digest = contentHash16(`${method}|${stableStringify(inputs)}`);
  return { code: `job-${digest.slice(0, 12)}`, idempotencyKey: `cj-${digest}` };
}

export interface SubmitScientificJob {
  /**
   * Curator-assigned code. Defaults to a deterministic content identity
   * (see `intentIdentity`): identical resubmits replay instead of
   * duplicating. Pass an explicit code only to name a real curation act.
   */
  code?: string;
  method: ComputeMethod;
  /** Validated method inputs; must carry kind equal to method. */
  inputs: Record<string, unknown>;
  sourceRefs?: string[];
  assumptions?: string;
  /**
   * Idempotency identity for this user intent. Defaults to the same
   * deterministic derivation as `code`, so retries of one intent replay.
   * Pass an explicit key to pin identity across attempts yourself; omit it
   * only via the default — never mint a fresh random key per attempt, which
   * would turn every retry into a duplicate job. No global state: identity
   * derives from (method, inputs), or from your explicit values.
   */
  idempotencyKey?: string;
}

/** Submit one scientific job; the kernel runs server-side at registration. */
export async function submitScientificJob(input: SubmitScientificJob): Promise<ScientificJob> {
  const identity = intentIdentity(input.method, input.inputs);
  return request<ScientificJob>(JOBS_URL, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({
      code: input.code ?? identity.code,
      method: input.method,
      inputs: input.inputs,
      sourceRefs: input.sourceRefs ?? [],
      assumptions: input.assumptions,
      idempotencyKey: input.idempotencyKey ?? identity.idempotencyKey,
      publicId: generateUuid7(),
    }),
  });
}

/** Read one job by curator-assigned code (either family). */
export async function getComputeJobByCode(code: string): Promise<ScientificJob> {
  return request<ScientificJob>(`${JOBS_URL}/by-code/${encodeURIComponent(code)}`, {
    method: 'GET',
  });
}

/** Friendly guidance for budget denials (reduce dataset, don't retry). */
export function isBudgetDenial(error: unknown): boolean {
  return error instanceof ComputeJobError && error.code === 'invalid_input';
}
