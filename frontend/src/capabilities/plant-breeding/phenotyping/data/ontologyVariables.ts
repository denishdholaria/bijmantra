import { StableCreateIdentity } from '@/shared/lib/uuid';
import { authBearerHeader } from '@/platform/auth/current-token';
import { devIdentityHeaders } from '@/config';

/**
 * Frozen ontology vocabulary cell contract client (OpenAPI `ontology-v1.json`).
 *
 * Purpose: the only cell-owned path the phenotyping organ uses for ontology
 * traits, methods, scales, and variables. It speaks the Rust boundary
 * contract exactly — camelCase fields, curator-assigned `code` unique per
 * tenant per kind, cell-issued UUIDv7 `publicId`, `idempotencyKey` +
 * `replayed` flag for identical replays. The four kinds stay distinct: a
 * variable is trait×method×scale, gated on all three component refs
 * in-tenant and stored opaque. `traitClass`/`methodClass` are free text
 * (never enums); `datatype`/`status` are restricted vocabularies;
 * `ontologyRefs` are opaque plain strings, never resolved. Attaches the
 * verified OIDC bearer token when Keycloak is active and opt-in dev identity
 * headers only when both `VITE_DEV_TENANT_ID` and `VITE_DEV_ACTOR_ID` are
 * set (mirroring the gateway's `BIJMANTRA_DEV_TRUST_HEADERS=1`).
 *
 * Phenotype relationship: an observation's `variableRef` is one of these
 * `publicId`s stored opaque by the phenotype cell — this client never writes
 * phenotype data and resolves nothing across cells.
 *
 * Non-responsibilities: no BrAPI shaping, no `apiClient`/`lib/api`, no cache
 * ownership (TanStack Query owns cache in the organ), no update/delete (the
 * contract is append-only), no trait lifecycle/versioning, no resolved
 * imports, no event publication.
 *
 * Invariants preserved: cell owns `ontology_trait`, `ontology_method`,
 * `ontology_scale`, `ontology_variable` + `ontology_audit` (one atomic commit
 * per registration); code uniqueness is DB-enforced; replay returns the
 * existing row with `replayed=true`; conflicting payload is `409
 * idempotency_conflict`; duplicate code is `422 invalid_input`; tenancy via
 * `app.tenant_id` RLS + kernel `admit_*` remains mandatory; rate-limit is
 * identity-keyed.
 */

export interface OntologyTrait {
  publicId: string;
  code: string;
  name: string;
  traitClass: string;
  description?: string;
  ontologyRefs: string[];
  replayed: boolean;
}

export interface OntologyMethod {
  publicId: string;
  code: string;
  name: string;
  methodClass: string;
  description?: string;
  formula?: string;
  replayed: boolean;
}

export interface OntologyScale {
  publicId: string;
  code: string;
  name: string;
  datatype: string;
  decimalPlaces?: number;
  validValues: string[];
  unit?: string;
  replayed: boolean;
}

export interface OntologyVariable {
  publicId: string;
  code: string;
  name: string;
  traitId: string;
  methodId: string;
  scaleId: string;
  growthStage?: string;
  status: string;
  replayed: boolean;
}

export interface OntologyRecordList<T> {
  data: T[];
  pagination: { page: number; pageSize: number; total: number };
}

export interface CreateOntologyTraitInput {
  code: string;
  name: string;
  traitClass: string;
  description?: string;
  ontologyRefs?: string[];
}

export interface CreateOntologyMethodInput {
  code: string;
  name: string;
  methodClass: string;
  description?: string;
  formula?: string;
}

export interface CreateOntologyScaleInput {
  code: string;
  name: string;
  datatype: string;
  decimalPlaces?: number;
  validValues?: string[];
  unit?: string;
}

export interface CreateOntologyVariableInput {
  code: string;
  name: string;
  traitId: string;
  methodId: string;
  scaleId: string;
  growthStage?: string;
  status?: string;
}

export interface OntologyApiErrorBody {
  success: false;
  error: { code: string; message: string };
}

export class OntologyApiError extends Error {
  readonly code: string;
  readonly status: number;
  constructor(code: string, message: string, status: number) {
    super(message);
    this.name = 'OntologyApiError';
    this.code = code;
    this.status = status;
  }
}

const TRAITS_URL = '/api/v2/ontology/traits';
const METHODS_URL = '/api/v2/ontology/methods';
const SCALES_URL = '/api/v2/ontology/scales';
const VARIABLES_URL = '/api/v2/ontology/variables';
const createIdentities = new StableCreateIdentity();

/** Scale datatype vocabulary (CO-aligned names, frozen by the contract). */
export const SCALE_DATATYPES: { code: string; label: string }[] = [
  { code: 'numeric', label: 'Numeric' },
  { code: 'nominal', label: 'Nominal' },
  { code: 'ordinal', label: 'Ordinal' },
  { code: 'text', label: 'Text' },
  { code: 'date', label: 'Date' },
  { code: 'duration', label: 'Duration' },
  { code: 'code', label: 'Code' },
];

/** Variable lifecycle statuses (registration defaults to `active`). */
export const VARIABLE_STATUSES: { code: string; label: string }[] = [
  { code: 'draft', label: 'Draft' },
  { code: 'active', label: 'Active' },
  { code: 'deprecated', label: 'Deprecated' },
];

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
    const body = (await response.json().catch(() => null)) as OntologyApiErrorBody | null;
    const code = body?.error?.code ?? 'transport_error';
    const message = body?.error?.message ?? `HTTP ${response.status}`;
    throw new OntologyApiError(code, message, response.status);
  }
  try {
    return (await response.json()) as T;
  } catch {
    throw new OntologyApiError('transport_error', 'Cell returned an unreadable response body.', response.status);
  }
}

export function isRetryableOntologyError(error: unknown): boolean {
  if (error instanceof OntologyApiError) {
    return error.status === 503 || error.code === 'transport_error' || error.code === 'not_ready';
  }
  return error instanceof TypeError;
}

async function createOntologyRecord<T>(scope: string, url: string, payload: object): Promise<T> {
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
    if (!isRetryableOntologyError(error)) createIdentities.clear(scope, payload);
    throw error;
  }
}

function errorMessageForCode(code: string, fallback: string): string {
  switch (code) {
    case 'idempotency_conflict':
      return 'The same idempotency key was already used with a different payload.';
    case 'invalid_input':
      return 'One or more fields are not valid — check the code, names, component references, datatype, decimal places, value bounds, or status.';
    case 'unauthorized':
      return 'Your session is not authorized for this operation.';
    case 'tenant_scope':
      return 'This term does not belong to your tenant scope.';
    case 'not_writer':
      return 'This cell instance is not the writer for your tenant — try the home shard.';
    case 'rate_limited':
      return 'Registration rate budget exhausted for this identity — retry in the next window.';
    case 'not_ready':
      return 'Ontology store is not ready — retry shortly.';
    case 'not_found':
      return 'No term with that code or id exists for this tenant.';
    default:
      return fallback;
  }
}

export function formatOntologyApiError(error: unknown): string {
  if (error instanceof OntologyApiError) return errorMessageForCode(error.code, error.message);
  return error instanceof Error ? error.message : 'Failed to complete ontology operation.';
}

export interface ListOptions {
  search?: string;
  page?: number;
  pageSize?: number;
}

function listUrl(base: string, options: ListOptions & { traitCode?: string } = {}): string {
  const params = new URLSearchParams();
  if (options.search) params.set('search', options.search);
  if (options.traitCode) params.set('traitCode', options.traitCode);
  if (options.page !== undefined) params.set('page', String(options.page));
  if (options.pageSize !== undefined) params.set('pageSize', String(options.pageSize));
  const q = params.toString() ? `?${params.toString()}` : '';
  return `${base}${q}`;
}

function trimmedOrUndefined(value?: string): string | undefined {
  const t = value?.trim();
  return t ? t : undefined;
}

function cleanedList(values?: string[]): string[] | undefined {
  if (!values) return undefined;
  const cleaned = values.map((v) => v.trim()).filter((v) => v.length > 0);
  return cleaned.length > 0 ? cleaned : undefined;
}

// ── Traits ──────────────────────────────────────────────────────────────────

export async function createOntologyTrait(
  input: CreateOntologyTraitInput,
): Promise<OntologyTrait> {
  return createOntologyRecord<OntologyTrait>('ontology-trait', TRAITS_URL, {
    code: input.code.trim(),
    name: input.name.trim(),
    traitClass: input.traitClass.trim(),
    description: trimmedOrUndefined(input.description),
    ontologyRefs: cleanedList(input.ontologyRefs),
  });
}

export async function listOntologyTraits(
  options: ListOptions = {},
): Promise<OntologyRecordList<OntologyTrait>> {
  return request<OntologyRecordList<OntologyTrait>>(listUrl(TRAITS_URL, options), {
    method: 'GET',
  });
}

export async function getOntologyTrait(publicId: string): Promise<OntologyTrait> {
  return request<OntologyTrait>(`${TRAITS_URL}/${encodeURIComponent(publicId)}`, {
    method: 'GET',
  });
}

export async function getOntologyTraitByCode(code: string): Promise<OntologyTrait> {
  return request<OntologyTrait>(`${TRAITS_URL}/by-code/${encodeURIComponent(code)}`, {
    method: 'GET',
  });
}

// ── Methods ─────────────────────────────────────────────────────────────────

export async function createOntologyMethod(
  input: CreateOntologyMethodInput,
): Promise<OntologyMethod> {
  return createOntologyRecord<OntologyMethod>('ontology-method', METHODS_URL, {
    code: input.code.trim(),
    name: input.name.trim(),
    methodClass: input.methodClass.trim(),
    description: trimmedOrUndefined(input.description),
    formula: trimmedOrUndefined(input.formula),
  });
}

export async function listOntologyMethods(
  options: ListOptions = {},
): Promise<OntologyRecordList<OntologyMethod>> {
  return request<OntologyRecordList<OntologyMethod>>(listUrl(METHODS_URL, options), {
    method: 'GET',
  });
}

export async function getOntologyMethod(publicId: string): Promise<OntologyMethod> {
  return request<OntologyMethod>(`${METHODS_URL}/${encodeURIComponent(publicId)}`, {
    method: 'GET',
  });
}

export async function getOntologyMethodByCode(code: string): Promise<OntologyMethod> {
  return request<OntologyMethod>(`${METHODS_URL}/by-code/${encodeURIComponent(code)}`, {
    method: 'GET',
  });
}

// ── Scales ──────────────────────────────────────────────────────────────────

export async function createOntologyScale(
  input: CreateOntologyScaleInput,
): Promise<OntologyScale> {
  return createOntologyRecord<OntologyScale>('ontology-scale', SCALES_URL, {
    code: input.code.trim(),
    name: input.name.trim(),
    datatype: input.datatype.trim(),
    decimalPlaces: input.decimalPlaces,
    validValues: cleanedList(input.validValues),
    unit: trimmedOrUndefined(input.unit),
  });
}

export async function listOntologyScales(
  options: ListOptions = {},
): Promise<OntologyRecordList<OntologyScale>> {
  return request<OntologyRecordList<OntologyScale>>(listUrl(SCALES_URL, options), {
    method: 'GET',
  });
}

export async function getOntologyScale(publicId: string): Promise<OntologyScale> {
  return request<OntologyScale>(`${SCALES_URL}/${encodeURIComponent(publicId)}`, {
    method: 'GET',
  });
}

export async function getOntologyScaleByCode(code: string): Promise<OntologyScale> {
  return request<OntologyScale>(`${SCALES_URL}/by-code/${encodeURIComponent(code)}`, {
    method: 'GET',
  });
}

// ── Variables ───────────────────────────────────────────────────────────────

export async function createOntologyVariable(
  input: CreateOntologyVariableInput,
): Promise<OntologyVariable> {
  return createOntologyRecord<OntologyVariable>('ontology-variable', VARIABLES_URL, {
    code: input.code.trim(),
    name: input.name.trim(),
    traitId: input.traitId.trim(),
    methodId: input.methodId.trim(),
    scaleId: input.scaleId.trim(),
    growthStage: trimmedOrUndefined(input.growthStage),
    status: trimmedOrUndefined(input.status),
  });
}

export async function listOntologyVariables(
  options: ListOptions & { traitCode?: string } = {},
): Promise<OntologyRecordList<OntologyVariable>> {
  return request<OntologyRecordList<OntologyVariable>>(listUrl(VARIABLES_URL, options), {
    method: 'GET',
  });
}

export async function getOntologyVariable(publicId: string): Promise<OntologyVariable> {
  return request<OntologyVariable>(`${VARIABLES_URL}/${encodeURIComponent(publicId)}`, {
    method: 'GET',
  });
}

export async function getOntologyVariableByCode(code: string): Promise<OntologyVariable> {
  return request<OntologyVariable>(`${VARIABLES_URL}/by-code/${encodeURIComponent(code)}`, {
    method: 'GET',
  });
}
