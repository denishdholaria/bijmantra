import { StableCreateIdentity } from '@/shared/lib/uuid';
import { authBearerHeader } from '@/platform/auth/current-token';
import { devIdentityHeaders } from '@/config';

/**
 * Frozen breeding record cell contract client (OpenAPI `breeding-v1.json`).
 *
 * Purpose: the only cell-owned path the breeding organ uses for crossing
 * projects and crosses in this slice. It speaks the Rust boundary contract
 * exactly — camelCase fields, curator-assigned `code` unique per tenant per
 * kind, cell-issued UUIDv7 `publicId`, `idempotencyKey` + `replayed` flag for
 * identical replays. Parent references (`femaleParent`, `maleParent`) are
 * opaque UUIDs: shape-checked by the cell, never resolved, never validated
 * against germplasm — a well-formed but nonexistent parent UUID is accepted
 * and stored by design (no cross-cell existence check, no germplasm read in
 * the write path). The optional `plannedCrossRef` link is preserved as an
 * opaque field; this slice never creates planned crosses (no planner
 * workflow). Attaches the verified OIDC bearer token when Keycloak is active
 * and opt-in dev identity headers only when both `VITE_DEV_TENANT_ID` and
 * `VITE_DEV_ACTOR_ID` are set (mirroring the gateway's
 * `BIJMANTRA_DEV_TRUST_HEADERS=1`).
 *
 * No compute→breeding motivation provenance is represented here: no
 * `analysisRefs`, no `sourceAnalysisIds`, no compute events. That decision
 * remains deferred-by-design.
 *
 * Non-responsibilities: no BrAPI shaping, no `apiClient`/`lib/api`, no cache
 * ownership (TanStack Query owns cache in the organ), no update/delete (the
 * contract is append-only), no progeny/pedigree/selection/analytics, no
 * event publication, no cross-cell resolution.
 *
 * Invariants preserved: cell owns `breeding_project`, `breeding_cross` (and
 * sibling tables) + `breeding_audit` (one atomic commit per registration);
 * code uniqueness is DB-enforced; `projectRef` existence-gated in-tenant;
 * replay returns the existing row with `replayed=true`; conflicting payload
 * is `409 idempotency_conflict`; duplicate code is `422 invalid_input`;
 * tenancy via `app.tenant_id` RLS + kernel `admit_*` remains mandatory;
 * rate-limit is identity-keyed.
 */

export interface BreedingProject {
  publicId: string;
  code: string;
  name: string;
  description?: string;
  crossingYear?: number;
  replayed: boolean;
}

export interface BreedingCross {
  publicId: string;
  code: string;
  name: string;
  projectRef: string;
  plannedCrossRef?: string;
  femaleParent: string;
  maleParent: string;
  crossType?: string;
  generation?: string;
  replayed: boolean;
}

export interface BreedingRecordList<T> {
  data: T[];
  pagination: { page: number; pageSize: number; total: number };
}

export interface CreateBreedingProjectInput {
  code: string;
  name: string;
  description?: string;
  crossingYear?: number;
}

export interface CreateBreedingCrossInput {
  code: string;
  name: string;
  projectRef: string;
  plannedCrossRef?: string;
  femaleParent: string;
  maleParent: string;
  crossType?: string;
  generation?: string;
}

export interface BreedingApiErrorBody {
  success: false;
  error: { code: string; message: string };
}

export class BreedingApiError extends Error {
  readonly code: string;
  readonly status: number;
  constructor(code: string, message: string, status: number) {
    super(message);
    this.name = 'BreedingApiError';
    this.code = code;
    this.status = status;
  }
}

const PROJECTS_URL = '/api/v2/breeding/projects';
const CROSSES_URL = '/api/v2/breeding/crosses';
const createIdentities = new StableCreateIdentity();

async function request<T>(url: string, init: RequestInit): Promise<T> {
  const headers: Record<string, string> = {
    accept: 'application/json',
    ...devIdentityHeaders(),
    ...(init.headers as Record<string, string> | undefined),
  };
  const authorization = authBearerHeader();
  if (authorization) headers.authorization = authorization;
  const response = await fetch(url, { ...init, headers });
  if (!response.ok) {
    const body = (await response.json().catch(() => null)) as BreedingApiErrorBody | null;
    const code = body?.error?.code ?? 'transport_error';
    const message = body?.error?.message ?? `HTTP ${response.status}`;
    throw new BreedingApiError(code, message, response.status);
  }
  try {
    return (await response.json()) as T;
  } catch {
    throw new BreedingApiError('transport_error', 'Cell returned an unreadable response body.', response.status);
  }
}

export function isRetryableBreedingError(error: unknown): boolean {
  if (error instanceof BreedingApiError) {
    return error.status === 503 || error.code === 'transport_error' || error.code === 'not_ready';
  }
  return error instanceof TypeError;
}

function errorMessageForCode(code: string, fallback: string): string {
  switch (code) {
    case 'idempotency_conflict':
      return 'The same idempotency key was already used with a different payload.';
    case 'invalid_input':
      return 'One or more fields are not valid — check the code, name, project reference, parent UUIDs, or year.';
    case 'unauthorized':
      return 'Your session is not authorized for this operation.';
    case 'tenant_scope':
      return 'This record does not belong to your tenant scope.';
    case 'not_writer':
      return 'This cell instance is not the writer for your tenant — try the home shard.';
    case 'rate_limited':
      return 'Registration rate budget exhausted for this identity — retry in the next window.';
    case 'not_ready':
      return 'Breeding store is not ready — retry shortly.';
    case 'not_found':
      return 'No record with that code or id exists for this tenant.';
    default:
      return fallback;
  }
}

export function formatBreedingApiError(error: unknown): string {
  if (error instanceof BreedingApiError) return errorMessageForCode(error.code, error.message);
  return error instanceof Error ? error.message : 'Failed to complete breeding operation.';
}

function trimmedOrUndefined(value?: string): string | undefined {
  const t = value?.trim();
  return t ? t : undefined;
}

// ── Projects ────────────────────────────────────────────────────────────────

export async function createBreedingProject(
  input: CreateBreedingProjectInput,
): Promise<BreedingProject> {
  const payload = {
    code: input.code.trim(),
    name: input.name.trim(),
    description: trimmedOrUndefined(input.description),
    crossingYear: input.crossingYear,
  };
  const identity = createIdentities.get('breeding-project', payload);
  try {
    const result = await request<BreedingProject>(PROJECTS_URL, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ ...payload, ...identity }),
    });
    createIdentities.clear('breeding-project', payload);
    return result;
  } catch (error) {
    if (!isRetryableBreedingError(error)) createIdentities.clear('breeding-project', payload);
    throw error;
  }
}

export async function listBreedingProjects(
  options: { search?: string; page?: number; pageSize?: number } = {},
): Promise<BreedingRecordList<BreedingProject>> {
  const params = new URLSearchParams();
  if (options.search) params.set('search', options.search);
  if (options.page !== undefined) params.set('page', String(options.page));
  if (options.pageSize !== undefined) params.set('pageSize', String(options.pageSize));
  const q = params.toString() ? `?${params.toString()}` : '';
  return request<BreedingRecordList<BreedingProject>>(`${PROJECTS_URL}${q}`, { method: 'GET' });
}

export async function getBreedingProject(publicId: string): Promise<BreedingProject> {
  return request<BreedingProject>(`${PROJECTS_URL}/${encodeURIComponent(publicId)}`, {
    method: 'GET',
  });
}

export async function getBreedingProjectByCode(code: string): Promise<BreedingProject> {
  return request<BreedingProject>(`${PROJECTS_URL}/by-code/${encodeURIComponent(code)}`, {
    method: 'GET',
  });
}

// ── Crosses ─────────────────────────────────────────────────────────────────

export async function createBreedingCross(
  input: CreateBreedingCrossInput,
): Promise<BreedingCross> {
  const payload = {
    code: input.code.trim(),
    name: input.name.trim(),
    projectRef: input.projectRef.trim(),
    plannedCrossRef: trimmedOrUndefined(input.plannedCrossRef),
    femaleParent: input.femaleParent.trim(),
    maleParent: input.maleParent.trim(),
    crossType: trimmedOrUndefined(input.crossType),
    generation: trimmedOrUndefined(input.generation),
  };
  const identity = createIdentities.get('breeding-cross', payload);
  try {
    const result = await request<BreedingCross>(CROSSES_URL, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ ...payload, ...identity }),
    });
    createIdentities.clear('breeding-cross', payload);
    return result;
  } catch (error) {
    if (!isRetryableBreedingError(error)) createIdentities.clear('breeding-cross', payload);
    throw error;
  }
}

export async function listBreedingCrosses(
  options: { search?: string; projectCode?: string; page?: number; pageSize?: number } = {},
): Promise<BreedingRecordList<BreedingCross>> {
  const params = new URLSearchParams();
  if (options.search) params.set('search', options.search);
  if (options.projectCode) params.set('projectCode', options.projectCode);
  if (options.page !== undefined) params.set('page', String(options.page));
  if (options.pageSize !== undefined) params.set('pageSize', String(options.pageSize));
  const q = params.toString() ? `?${params.toString()}` : '';
  return request<BreedingRecordList<BreedingCross>>(`${CROSSES_URL}${q}`, { method: 'GET' });
}

export async function getBreedingCross(publicId: string): Promise<BreedingCross> {
  return request<BreedingCross>(`${CROSSES_URL}/${encodeURIComponent(publicId)}`, {
    method: 'GET',
  });
}

export async function getBreedingCrossByCode(code: string): Promise<BreedingCross> {
  return request<BreedingCross>(`${CROSSES_URL}/by-code/${encodeURIComponent(code)}`, {
    method: 'GET',
  });
}
