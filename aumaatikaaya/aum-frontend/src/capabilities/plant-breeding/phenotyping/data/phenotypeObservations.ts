import { StableCreateIdentity } from '@/shared/lib/uuid';
import { authBearerHeader } from '@/platform/auth/current-token';
import { devIdentityHeaders } from '@/config';

/**
 * Frozen phenotype observation cell contract client (OpenAPI `phenotype-v1.json`).
 *
 * Purpose: the only cell-owned path the phenotyping organ uses for observation
 * units and observations. It speaks the Rust boundary contract exactly — camelCase
 * fields, curator-assigned `code` unique per tenant per kind, opaque
 * `germplasmRef`/`studyRef`/`variableRef` UUIDv7 public ids stored verbatim
 * and never resolved, `value` opaque string ≤1000, `observedAt` strict RFC3339
 * preserved byte-identical, `idempotencyKey` + `publicId` stability,
 * `replayed` flag for identical replays. Attaches the verified OIDC bearer token
 * when Keycloak is active and opt-in dev identity headers only when both
 * `VITE_DEV_TENANT_ID` and `VITE_DEV_ACTOR_ID` are set (mirroring the
 * gateway's `BIJMANTRA_DEV_TRUST_HEADERS=1`).
 *
 * Non-responsibilities: no BrAPI shaping, no `apiClient`/`lib/api`, no cache
 * ownership (TanStack Query owns cache in the organ), no value parsing,
 * no event publication, no cross-cell resolution.
 *
 * Invariants preserved: cell owns `phenotype_unit`, `phenotype_observation`,
 * `phenotype_audit` (one atomic commit per registration); code uniqueness is DB-
 * enforced; `unitRef` existence is gated; replay returns existing row with
 * `replayed=true`; conflicting payload is `409 idempotency_conflict`; duplicate
 * code is `422 invalid_input`; tenancy via `app.tenant_id` RLS + kernel
 * `admit_*` remains mandatory; rate-limit is identity-keyed.
 */

export interface PhenotypeUnit {
  publicId: string;
  code: string;
  name: string;
  level?: string;
  germplasmRef?: string;
  studyRef?: string;
  replayed: boolean;
}

export interface PhenotypeObservation {
  publicId: string;
  code: string;
  variableRef: string;
  unitRef: string;
  value: string;
  observedAt?: string;
  replayed: boolean;
}

export interface PhenotypeUnitList {
  data: PhenotypeUnit[];
  pagination: { page: number; pageSize: number; total: number };
}

export interface PhenotypeObservationList {
  data: PhenotypeObservation[];
  pagination: { page: number; pageSize: number; total: number };
}

export interface CreatePhenotypeUnitInput {
  code: string;
  name: string;
  level?: string;
  germplasmRef?: string;
  studyRef?: string;
}

export interface CreatePhenotypeObservationInput {
  code: string;
  variableRef: string;
  unitRef: string;
  value: string;
  observedAt?: string;
}

export interface PhenotypeApiErrorBody {
  success: false;
  error: { code: string; message: string };
}

export class PhenotypeApiError extends Error {
  readonly code: string;
  readonly status: number;
  constructor(code: string, message: string, status: number) {
    super(message);
    this.name = 'PhenotypeApiError';
    this.code = code;
    this.status = status;
  }
}

const UNITS_URL = '/api/v2/phenotype/units';
const OBSERVATIONS_URL = '/api/v2/phenotype/observations';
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
    const body = (await response.json().catch(() => null)) as PhenotypeApiErrorBody | null;
    const code = body?.error?.code ?? 'transport_error';
    const message = body?.error?.message ?? `HTTP ${response.status}`;
    throw new PhenotypeApiError(code, message, response.status);
  }
  try {
    return (await response.json()) as T;
  } catch {
    throw new PhenotypeApiError('transport_error', 'Cell returned an unreadable response body.', response.status);
  }
}

export function isRetryablePhenotypeError(error: unknown): boolean {
  if (error instanceof PhenotypeApiError) {
    return error.status === 503 || error.code === 'transport_error' || error.code === 'not_ready' || error.code === 'event_backlog_exceeded';
  }
  return error instanceof TypeError;
}

async function createPhenotypeRecord<T>(scope: string, url: string, payload: object): Promise<T> {
  const identity = createIdentities.get(scope, payload);
  try {
    const result = await request<T>(url, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ ...payload, ...identity }),
    });
    createIdentities.clear(scope, payload);
    return result;
  } catch (error) {
    if (!isRetryablePhenotypeError(error)) createIdentities.clear(scope, payload);
    throw error;
  }
}

function errorMessageForCode(code: string, fallback: string): string {
  switch (code) {
    case 'idempotency_conflict':
      return 'The same idempotency key was already used with a different payload.';
    case 'invalid_input':
      return 'One or more fields are not valid — check the code, name, value, UUID refs, or timestamp.';
    case 'unauthorized':
      return 'Your session is not authorized for this operation.';
    case 'tenant_scope':
      return 'This record does not belong to your tenant scope.';
    case 'not_writer':
      return 'This cell instance is not the writer for your tenant — try the home shard.';
    case 'rate_limited':
      return 'Registration rate budget exhausted for this identity — retry in the next window.';
    case 'not_ready':
      return 'Phenotype store is not ready — retry shortly.';
    case 'not_found':
      return 'No record with that code or id exists for this tenant.';
    default:
      return fallback;
  }
}

export function formatPhenotypeApiError(error: unknown): string {
  if (error instanceof PhenotypeApiError) return errorMessageForCode(error.code, error.message);
  return error instanceof Error ? error.message : 'Failed to complete phenotype operation.';
}

// ── Units ───────────────────────────────────────────────────────────────────

export async function createPhenotypeUnit(input: CreatePhenotypeUnitInput): Promise<PhenotypeUnit> {
  return createPhenotypeRecord<PhenotypeUnit>('phenotype-unit', UNITS_URL, {
    code: input.code.trim(),
    name: input.name.trim(),
    level: input.level?.trim() || undefined,
    germplasmRef: input.germplasmRef?.trim() || undefined,
    studyRef: input.studyRef?.trim() || undefined,
  });
}

export async function listPhenotypeUnits(
  options: { search?: string; studyRef?: string; page?: number; pageSize?: number } = {},
): Promise<PhenotypeUnitList> {
  const params = new URLSearchParams();
  if (options.search) params.set('search', options.search);
  // Exact study-ref match on the stored opaque ref; never resolved. Passed
  // through verbatim like variableRef — malformed values match nothing.
  if (options.studyRef) params.set('studyRef', options.studyRef);
  if (options.page !== undefined) params.set('page', String(options.page));
  if (options.pageSize !== undefined) params.set('pageSize', String(options.pageSize));
  const q = params.toString() ? `?${params.toString()}` : '';
  return request<PhenotypeUnitList>(`${UNITS_URL}${q}`, { method: 'GET' });
}

export async function getPhenotypeUnit(publicId: string): Promise<PhenotypeUnit> {
  return request<PhenotypeUnit>(`${UNITS_URL}/${encodeURIComponent(publicId)}`, { method: 'GET' });
}

export async function getPhenotypeUnitByCode(code: string): Promise<PhenotypeUnit> {
  return request<PhenotypeUnit>(`${UNITS_URL}/by-code/${encodeURIComponent(code)}`, { method: 'GET' });
}

// ── Observations ────────────────────────────────────────────────────────────

export async function createPhenotypeObservation(input: CreatePhenotypeObservationInput): Promise<PhenotypeObservation> {
  return createPhenotypeRecord<PhenotypeObservation>('phenotype-observation', OBSERVATIONS_URL, {
    code: input.code.trim(),
    variableRef: input.variableRef.trim(),
    unitRef: input.unitRef.trim(),
    value: input.value,
    observedAt: input.observedAt?.trim() || undefined,
  });
}

export async function listPhenotypeObservations(
  options: { search?: string; unitCode?: string; variableRef?: string; page?: number; pageSize?: number } = {},
): Promise<PhenotypeObservationList> {
  const params = new URLSearchParams();
  if (options.search) params.set('search', options.search);
  if (options.unitCode) params.set('unitCode', options.unitCode);
  if (options.variableRef) params.set('variableRef', options.variableRef);
  if (options.page !== undefined) params.set('page', String(options.page));
  if (options.pageSize !== undefined) params.set('pageSize', String(options.pageSize));
  const q = params.toString() ? `?${params.toString()}` : '';
  return request<PhenotypeObservationList>(`${OBSERVATIONS_URL}${q}`, { method: 'GET' });
}

export async function getPhenotypeObservation(publicId: string): Promise<PhenotypeObservation> {
  return request<PhenotypeObservation>(`${OBSERVATIONS_URL}/${encodeURIComponent(publicId)}`, { method: 'GET' });
}

export async function getPhenotypeObservationByCode(code: string): Promise<PhenotypeObservation> {
  return request<PhenotypeObservation>(`${OBSERVATIONS_URL}/by-code/${encodeURIComponent(code)}`, { method: 'GET' });
}
