import { StableCreateIdentity } from '@/shared/lib/uuid';
import { authBearerHeader } from '@/platform/auth/current-token';
import { devIdentityHeaders } from '@/config';

/**
 * Frozen breeding selection verdict contract client (OpenAPI `breeding-v1.json`).
 *
 * Purpose: the only cell-owned path the breeding organ uses for
 * breeder-entered selection verdicts. It speaks the Rust boundary contract
 * exactly — camelCase fields, curator-assigned `code` unique per tenant,
 * cell-issued UUIDv7 `publicId`, `idempotencyKey` + `replayed` flag for
 * identical replays. A verdict records a human decision (`advance` | `reject`
 * | `hold` | `release`) about an opaque subject with optional opaque trial
 * context and free-text notes. Subject and trial references are UUIDs that
 * are shape-checked by the cell and never resolved — a well-formed but
 * nonexistent subject is accepted and stored by design. Attaches the verified
 * OIDC bearer token when Keycloak is active and opt-in dev identity headers
 * only when both `VITE_DEV_TENANT_ID` and `VITE_DEV_ACTOR_ID` are set
 * (mirroring the gateway's `BIJMANTRA_DEV_TRUST_HEADERS=1`).
 *
 * This is a verdict record, not a recommendation: no analysis references, no
 * model versions, no scores, no evidence bindings. Those remain
 * deferred-by-design and must not be smuggled in through notes conventions.
 *
 * Non-responsibilities: no BrAPI shaping, no `apiClient`/`lib/api`, no cache
 * ownership (TanStack Query owns cache in the organ), no update/delete (the
 * contract is append-only), no candidate workflows, no analytics, no event
 * publication, no cross-cell resolution.
 *
 * Invariants preserved: breeding cell owns `breeding_selection` +
 * `breeding_audit` (one atomic commit per registration); code uniqueness is
 * DB-enforced; replay returns the existing row with `replayed=true`;
 * conflicting payload is `409 idempotency_conflict`; duplicate code is `422
 * invalid_input`; tenancy via `app.tenant_id` RLS + kernel `admit_*` remains
 * mandatory; rate-limit is identity-keyed.
 */

export type SelectionDecision = 'advance' | 'reject' | 'hold' | 'release';

export const SELECTION_DECISIONS: { code: SelectionDecision; label: string }[] = [
  { code: 'advance', label: 'Advance' },
  { code: 'reject', label: 'Reject' },
  { code: 'hold', label: 'Hold' },
  { code: 'release', label: 'Release' },
];

export interface SelectionVerdict {
  publicId: string;
  code: string;
  name: string;
  subjectRef: string;
  decision: SelectionDecision;
  trialRef?: string;
  notes?: string;
  replayed: boolean;
}

export interface SelectionVerdictList {
  data: SelectionVerdict[];
  pagination: { page: number; pageSize: number; total: number };
}

export interface CreateSelectionVerdictInput {
  code: string;
  name: string;
  subjectRef: string;
  decision: SelectionDecision;
  trialRef?: string;
  notes?: string;
}

export interface SelectionApiErrorBody {
  success: false;
  error: { code: string; message: string };
}

export class SelectionApiError extends Error {
  readonly code: string;
  readonly status: number;
  constructor(code: string, message: string, status: number) {
    super(message);
    this.name = 'SelectionApiError';
    this.code = code;
    this.status = status;
  }
}

const SELECTIONS_URL = '/api/v2/breeding/selections';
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
    const body = (await response.json().catch(() => null)) as SelectionApiErrorBody | null;
    const code = body?.error?.code ?? 'transport_error';
    const message = body?.error?.message ?? `HTTP ${response.status}`;
    throw new SelectionApiError(code, message, response.status);
  }
  try {
    return (await response.json()) as T;
  } catch {
    throw new SelectionApiError('transport_error', 'Cell returned an unreadable response body.', response.status);
  }
}

export function isRetryableSelectionError(error: unknown): boolean {
  if (error instanceof SelectionApiError) {
    return error.status === 503 || error.code === 'transport_error' || error.code === 'not_ready';
  }
  return error instanceof TypeError;
}

function errorMessageForCode(code: string, fallback: string): string {
  switch (code) {
    case 'idempotency_conflict':
      return 'The same idempotency key was already used with a different payload.';
    case 'invalid_input':
      return 'One or more fields are not valid — check the code, name, subject UUID, verdict, or trial UUID.';
    case 'unauthorized':
      return 'Your session is not authorized for this operation.';
    case 'tenant_scope':
      return 'This verdict does not belong to your tenant scope.';
    case 'not_writer':
      return 'This cell instance is not the writer for your tenant — try the home shard.';
    case 'rate_limited':
      return 'Registration rate budget exhausted for this identity — retry in the next window.';
    case 'not_ready':
      return 'Breeding store is not ready — retry shortly.';
    case 'not_found':
      return 'No verdict with that code or id exists for this tenant.';
    default:
      return fallback;
  }
}

export function formatSelectionApiError(error: unknown): string {
  if (error instanceof SelectionApiError) return errorMessageForCode(error.code, error.message);
  return error instanceof Error ? error.message : 'Failed to complete selection operation.';
}

function trimmedOrUndefined(value?: string): string | undefined {
  const t = value?.trim();
  return t ? t : undefined;
}

export async function createSelectionVerdict(
  input: CreateSelectionVerdictInput,
): Promise<SelectionVerdict> {
  const payload = {
    code: input.code.trim(),
    name: input.name.trim(),
    subjectRef: input.subjectRef.trim(),
    decision: input.decision,
    trialRef: trimmedOrUndefined(input.trialRef),
    notes: trimmedOrUndefined(input.notes),
  };
  const identity = createIdentities.get('breeding-selection', payload);
  try {
    const result = await request<SelectionVerdict>(SELECTIONS_URL, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ ...payload, ...identity }),
    });
    createIdentities.clear('breeding-selection', payload);
    return result;
  } catch (error) {
    if (!isRetryableSelectionError(error)) createIdentities.clear('breeding-selection', payload);
    throw error;
  }
}

export async function listSelectionVerdicts(
  options: { search?: string; subjectRef?: string; page?: number; pageSize?: number } = {},
): Promise<SelectionVerdictList> {
  const params = new URLSearchParams();
  if (options.search) params.set('search', options.search);
  if (options.subjectRef) params.set('subjectRef', options.subjectRef);
  if (options.page !== undefined) params.set('page', String(options.page));
  if (options.pageSize !== undefined) params.set('pageSize', String(options.pageSize));
  const q = params.toString() ? `?${params.toString()}` : '';
  return request<SelectionVerdictList>(`${SELECTIONS_URL}${q}`, { method: 'GET' });
}

export async function getSelectionVerdict(publicId: string): Promise<SelectionVerdict> {
  return request<SelectionVerdict>(`${SELECTIONS_URL}/${encodeURIComponent(publicId)}`, {
    method: 'GET',
  });
}

export async function getSelectionVerdictByCode(code: string): Promise<SelectionVerdict> {
  return request<SelectionVerdict>(`${SELECTIONS_URL}/by-code/${encodeURIComponent(code)}`, {
    method: 'GET',
  });
}
