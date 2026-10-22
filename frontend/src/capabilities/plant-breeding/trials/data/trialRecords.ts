import { StableCreateIdentity } from '@/shared/lib/uuid';
import { authBearerHeader } from '@/platform/auth/current-token';
import { devIdentityHeaders } from '@/config';

/**
 * Frozen trial/study cell contract client (OpenAPI `trial-v1.json`).
 *
 * Purpose: the only cell-owned path the trials organ uses for program,
 * location, season, trial, and study records. It speaks the Rust boundary
 * contract exactly — camelCase fields, curator-assigned `code` unique per
 * tenant per kind, `publicId` UUIDv7 cell-issued (client-minted on create,
 * round-tripped verbatim), component refs (`programId`, `trialId`,
 * `locationId`, `seasonId`) stored opaque and existence-gated in-tenant,
 * `layoutRefs` plain bounded strings (NOT UUIDs, never resolved),
 * `idempotencyKey` + `replayed` flag for identical replays. Attaches the
 * verified OIDC bearer token when Keycloak is active and opt-in dev identity
 * headers only when both `VITE_DEV_TENANT_ID` and `VITE_DEV_ACTOR_ID` are
 * set (mirroring the gateway's `BIJMANTRA_DEV_TRUST_HEADERS=1`).
 *
 * Chain (contract-mandated, not collapsed): program → location + season +
 * trial (programId gated) → study (trialId + locationId + seasonId gated).
 * A trial spans locations and seasons only through its studies; there are no
 * trial-level location/season columns.
 *
 * Non-responsibilities: no BrAPI shaping, no `apiClient`/`lib/api`, no cache
 * ownership (TanStack Query owns cache in the organ), no date/coordinate/
 * person semantics (deliberately absent from the contract), no event
 * publication, no cross-cell resolution.
 *
 * Invariants preserved: cell owns `trial_program`, `trial_location`,
 * `trial_season`, `trial_trial`, `trial_study`, `trial_audit` (one atomic
 * commit per registration); code uniqueness is DB-enforced; replays return
 * the existing row with `replayed=true`; conflicting payload is
 * `409 idempotency_conflict`; duplicate code is `422 invalid_input`;
 * tenancy via `app.tenant_id` RLS + kernel `admit_*` remains mandatory;
 * rate-limit is identity-keyed.
 */

export interface TrialProgram {
  publicId: string;
  code: string;
  name: string;
  objective?: string;
  leadPerson?: string;
  replayed: boolean;
}

export interface TrialLocation {
  publicId: string;
  code: string;
  name: string;
  locationType?: string;
  countryCode?: string;
  replayed: boolean;
}

export interface TrialSeason {
  publicId: string;
  code: string;
  name: string;
  year?: number;
  replayed: boolean;
}

export interface TrialTrial {
  publicId: string;
  code: string;
  name: string;
  programId: string;
  description?: string;
  replayed: boolean;
}

export interface TrialStudy {
  publicId: string;
  code: string;
  name: string;
  trialId: string;
  locationId: string;
  seasonId: string;
  studyType?: string;
  description?: string;
  layoutRefs: string[];
  replayed: boolean;
}

export interface TrialRecordList<T> {
  data: T[];
  pagination: { page: number; pageSize: number; total: number };
}

export interface CreateTrialProgramInput {
  code: string;
  name: string;
  objective?: string;
  leadPerson?: string;
}

export interface CreateTrialLocationInput {
  code: string;
  name: string;
  locationType?: string;
  countryCode?: string;
}

export interface CreateTrialSeasonInput {
  code: string;
  name: string;
  year?: number;
}

export interface CreateTrialTrialInput {
  code: string;
  name: string;
  programId: string;
  description?: string;
}

export interface CreateTrialStudyInput {
  code: string;
  name: string;
  trialId: string;
  locationId: string;
  seasonId: string;
  studyType?: string;
  description?: string;
  layoutRefs?: string[];
}

export interface TrialApiErrorBody {
  success: false;
  error: { code: string; message: string };
}

export class TrialApiError extends Error {
  readonly code: string;
  readonly status: number;
  constructor(code: string, message: string, status: number) {
    super(message);
    this.name = 'TrialApiError';
    this.code = code;
    this.status = status;
  }
}

const PROGRAMS_URL = '/api/v2/trials/programs';
const LOCATIONS_URL = '/api/v2/trials/locations';
const SEASONS_URL = '/api/v2/trials/seasons';
const TRIALS_URL = '/api/v2/trials/trials';
const STUDIES_URL = '/api/v2/trials/studies';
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
    const body = (await response.json().catch(() => null)) as TrialApiErrorBody | null;
    const code = body?.error?.code ?? 'transport_error';
    const message = body?.error?.message ?? `HTTP ${response.status}`;
    throw new TrialApiError(code, message, response.status);
  }
  try {
    return (await response.json()) as T;
  } catch {
    throw new TrialApiError('transport_error', 'Cell returned an unreadable response body.', response.status);
  }
}

export function isRetryableTrialError(error: unknown): boolean {
  if (error instanceof TrialApiError) {
    return error.status === 503 || error.code === 'transport_error' || error.code === 'not_ready' || error.code === 'event_backlog_exceeded';
  }
  return error instanceof TypeError;
}

async function createTrialRecord<T>(scope: string, url: string, payload: object): Promise<T> {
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
    if (!isRetryableTrialError(error)) createIdentities.clear(scope, payload);
    throw error;
  }
}

function errorMessageForCode(code: string, fallback: string): string {
  switch (code) {
    case 'idempotency_conflict':
      return 'The same idempotency key was already used with a different payload.';
    case 'invalid_input':
      return 'One or more fields are not valid — check the code, name, UUID refs, country code, year, or layout refs.';
    case 'unauthorized':
      return 'Your session is not authorized for this operation.';
    case 'tenant_scope':
      return 'This record does not belong to your tenant scope.';
    case 'not_writer':
      return 'This cell instance is not the writer for your tenant — try the home shard.';
    case 'rate_limited':
      return 'Registration rate budget exhausted for this identity — retry in the next window.';
    case 'not_ready':
      return 'Trial store is not ready — retry shortly.';
    case 'not_found':
      return 'No record with that code or id exists for this tenant.';
    default:
      return fallback;
  }
}

export function formatTrialApiError(error: unknown): string {
  if (error instanceof TrialApiError) return errorMessageForCode(error.code, error.message);
  return error instanceof Error ? error.message : 'Failed to complete trial operation.';
}

export interface ListOptions {
  search?: string;
  page?: number;
  pageSize?: number;
}

function listUrl(base: string, options: ListOptions & { trialCode?: string } = {}): string {
  const params = new URLSearchParams();
  if (options.search) params.set('search', options.search);
  if (options.trialCode) params.set('trialCode', options.trialCode);
  if (options.page !== undefined) params.set('page', String(options.page));
  if (options.pageSize !== undefined) params.set('pageSize', String(options.pageSize));
  const q = params.toString() ? `?${params.toString()}` : '';
  return `${base}${q}`;
}

function trimmedOrUndefined(value?: string): string | undefined {
  const t = value?.trim();
  return t ? t : undefined;
}

// ── Programs ────────────────────────────────────────────────────────────────

export async function createTrialProgram(input: CreateTrialProgramInput): Promise<TrialProgram> {
  return createTrialRecord<TrialProgram>('trial-program', PROGRAMS_URL, {
    code: input.code.trim(),
    name: input.name.trim(),
    objective: trimmedOrUndefined(input.objective),
    leadPerson: trimmedOrUndefined(input.leadPerson),
  });
}

export async function listTrialPrograms(options: ListOptions = {}): Promise<TrialRecordList<TrialProgram>> {
  return request<TrialRecordList<TrialProgram>>(listUrl(PROGRAMS_URL, options), { method: 'GET' });
}

export async function getTrialProgram(publicId: string): Promise<TrialProgram> {
  return request<TrialProgram>(`${PROGRAMS_URL}/${encodeURIComponent(publicId)}`, { method: 'GET' });
}

export async function getTrialProgramByCode(code: string): Promise<TrialProgram> {
  return request<TrialProgram>(`${PROGRAMS_URL}/by-code/${encodeURIComponent(code)}`, { method: 'GET' });
}

// ── Locations ───────────────────────────────────────────────────────────────

export async function createTrialLocation(input: CreateTrialLocationInput): Promise<TrialLocation> {
  return createTrialRecord<TrialLocation>('trial-location', LOCATIONS_URL, {
    code: input.code.trim(),
    name: input.name.trim(),
    locationType: trimmedOrUndefined(input.locationType),
    countryCode: trimmedOrUndefined(input.countryCode),
  });
}

export async function listTrialLocations(options: ListOptions = {}): Promise<TrialRecordList<TrialLocation>> {
  return request<TrialRecordList<TrialLocation>>(listUrl(LOCATIONS_URL, options), { method: 'GET' });
}

export async function getTrialLocation(publicId: string): Promise<TrialLocation> {
  return request<TrialLocation>(`${LOCATIONS_URL}/${encodeURIComponent(publicId)}`, { method: 'GET' });
}

export async function getTrialLocationByCode(code: string): Promise<TrialLocation> {
  return request<TrialLocation>(`${LOCATIONS_URL}/by-code/${encodeURIComponent(code)}`, { method: 'GET' });
}

// ── Seasons ─────────────────────────────────────────────────────────────────

export async function createTrialSeason(input: CreateTrialSeasonInput): Promise<TrialSeason> {
  return createTrialRecord<TrialSeason>('trial-season', SEASONS_URL, {
    code: input.code.trim(),
    name: input.name.trim(),
    year: input.year,
  });
}

export async function listTrialSeasons(options: ListOptions = {}): Promise<TrialRecordList<TrialSeason>> {
  return request<TrialRecordList<TrialSeason>>(listUrl(SEASONS_URL, options), { method: 'GET' });
}

export async function getTrialSeason(publicId: string): Promise<TrialSeason> {
  return request<TrialSeason>(`${SEASONS_URL}/${encodeURIComponent(publicId)}`, { method: 'GET' });
}

export async function getTrialSeasonByCode(code: string): Promise<TrialSeason> {
  return request<TrialSeason>(`${SEASONS_URL}/by-code/${encodeURIComponent(code)}`, { method: 'GET' });
}

// ── Trials ──────────────────────────────────────────────────────────────────

export async function createTrialTrial(input: CreateTrialTrialInput): Promise<TrialTrial> {
  return createTrialRecord<TrialTrial>('trial-trial', TRIALS_URL, {
    code: input.code.trim(),
    name: input.name.trim(),
    programId: input.programId.trim(),
    description: trimmedOrUndefined(input.description),
  });
}

export async function listTrialTrials(options: ListOptions = {}): Promise<TrialRecordList<TrialTrial>> {
  return request<TrialRecordList<TrialTrial>>(listUrl(TRIALS_URL, options), { method: 'GET' });
}

export async function getTrialTrial(publicId: string): Promise<TrialTrial> {
  return request<TrialTrial>(`${TRIALS_URL}/${encodeURIComponent(publicId)}`, { method: 'GET' });
}

export async function getTrialTrialByCode(code: string): Promise<TrialTrial> {
  return request<TrialTrial>(`${TRIALS_URL}/by-code/${encodeURIComponent(code)}`, { method: 'GET' });
}

// ── Studies ─────────────────────────────────────────────────────────────────

export async function createTrialStudy(input: CreateTrialStudyInput): Promise<TrialStudy> {
  return createTrialRecord<TrialStudy>('trial-study', STUDIES_URL, {
    code: input.code.trim(),
    name: input.name.trim(),
    trialId: input.trialId.trim(),
    locationId: input.locationId.trim(),
    seasonId: input.seasonId.trim(),
    studyType: trimmedOrUndefined(input.studyType),
    description: trimmedOrUndefined(input.description),
    layoutRefs: input.layoutRefs?.map((r) => r.trim()).filter((r) => r.length > 0),
  });
}

export async function listTrialStudies(
  options: ListOptions & { trialCode?: string } = {},
): Promise<TrialRecordList<TrialStudy>> {
  return request<TrialRecordList<TrialStudy>>(listUrl(STUDIES_URL, options), { method: 'GET' });
}

export async function getTrialStudy(publicId: string): Promise<TrialStudy> {
  return request<TrialStudy>(`${STUDIES_URL}/${encodeURIComponent(publicId)}`, { method: 'GET' });
}

export async function getTrialStudyByCode(code: string): Promise<TrialStudy> {
  return request<TrialStudy>(`${STUDIES_URL}/by-code/${encodeURIComponent(code)}`, { method: 'GET' });
}
