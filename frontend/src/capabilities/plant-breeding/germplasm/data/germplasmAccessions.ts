import { StableCreateIdentity } from '@/shared/lib/uuid';
import { authBearerHeader } from '@/platform/auth/current-token';
import { devIdentityHeaders } from '@/config';

/**
 * Frozen germplasm passport cell contract client (OpenAPI `germplasm-v1.json`).
 *
 * Purpose: the only cell-owned path the germplasm organ uses for accession
 * identity and MCPD passport records. It speaks the Rust boundary contract
 * exactly — camelCase fields, curator-assigned `accessionNumber` (MCPD
 * ACCENUMB, unique per tenant), cell-issued UUIDv7 `publicId`,
 * `idempotencyKey` + `replayed` flag for identical replays, MCPD passport
 * fields with frozen validation (taxon charset, ISO3 origin, YYYYMMDD
 * acquisition date, restricted biological-status/storage sets, opaque
 * pedigree refs as plain bounded strings). Attaches the verified OIDC bearer
 * token when Keycloak is active and opt-in dev identity headers only when
 * both `VITE_DEV_TENANT_ID` and `VITE_DEV_ACTOR_ID` are set (mirroring the
 * gateway's `BIJMANTRA_DEV_TRUST_HEADERS=1`).
 *
 * Identity policy: `accessionNumber` is the curator-assigned agricultural
 * identity and is never replaced by UUIDv7; `publicId` is the cell-issued
 * platform identity minted client-side on create and round-tripped verbatim.
 * Pedigree refs are opaque free text, never UUID-parsed, never resolved.
 *
 * Non-responsibilities: no BrAPI shaping, no `apiClient`/`lib/api`, no cache
 * ownership (TanStack Query owns cache in the organ), no update/delete (the
 * contract is append-only), no inventory/title/GRIN semantics, no event
 * publication, no cross-cell resolution.
 *
 * Invariants preserved: cell owns `germplasm_accession` + `germplasm_audit`
 * (one atomic commit per registration); number uniqueness is DB-enforced;
 * replay returns the existing row with `replayed=true`; conflicting payload
 * is `409 idempotency_conflict`; duplicate number is `422 invalid_input`;
 * tenancy via `app.tenant_id` RLS + kernel `admit_*` remains mandatory;
 * rate-limit is identity-keyed.
 */

export interface GermplasmAccession {
  publicId: string;
  accessionNumber: string;
  accessionName?: string;
  genus: string;
  species: string;
  subtaxa?: string;
  instituteCode?: string;
  originCountry?: string;
  acquisitionDate?: string;
  biologicalStatus?: string;
  storageType?: string;
  pedigreeRefs: string[];
  replayed: boolean;
}

export interface GermplasmAccessionList {
  data: GermplasmAccession[];
  pagination: { page: number; pageSize: number; total: number };
}

export interface CreateGermplasmAccessionInput {
  accessionNumber: string;
  accessionName?: string;
  genus: string;
  species: string;
  subtaxa?: string;
  instituteCode?: string;
  originCountry?: string;
  acquisitionDate?: string;
  biologicalStatus?: string;
  storageType?: string;
  pedigreeRefs?: string[];
}

export interface GermplasmApiErrorBody {
  success: false;
  error: { code: string; message: string };
}

export class GermplasmApiError extends Error {
  readonly code: string;
  readonly status: number;
  constructor(code: string, message: string, status: number) {
    super(message);
    this.name = 'GermplasmApiError';
    this.code = code;
    this.status = status;
  }
}

const ACCESSIONS_URL = '/api/v2/germplasm/accessions';
const createIdentities = new StableCreateIdentity();

/** MCPD SAMPSTAT biological-status codes accepted by the frozen contract. */
export const BIOLOGICAL_STATUSES: { code: string; label: string }[] = [
  { code: '100', label: 'Wild' },
  { code: '110', label: 'Natural' },
  { code: '200', label: 'Weedy' },
  { code: '300', label: 'Traditional cultivar/landrace' },
  { code: '400', label: 'Breeding/research material' },
  { code: '410', label: "Breeder's line" },
  { code: '411', label: 'Synthetic population' },
  { code: '412', label: 'Hybrid' },
  { code: '413', label: 'Founder stock/base population' },
  { code: '414', label: 'Mutant' },
  { code: '415', label: 'Near isogenic line' },
  { code: '420', label: 'Genetic stock' },
  { code: '421', label: 'Wild relative' },
  { code: '422', label: 'Intergeneric hybrid' },
  { code: '423', label: 'Interspecific hybrid' },
  { code: '424', label: 'Intraspecific hybrid' },
  { code: '500', label: 'Advanced/improved cultivar' },
  { code: '600', label: 'GMO' },
  { code: '999', label: 'Other' },
];

/** MCPD STORAGE codes accepted by the frozen contract. */
export const STORAGE_TYPES: { code: string; label: string }[] = [
  { code: '10', label: 'Seed collection (long term)' },
  { code: '11', label: 'Seed collection (medium term)' },
  { code: '12', label: 'Seed collection (short term)' },
  { code: '13', label: 'Seed collection (working)' },
  { code: '14', label: 'Seed collection (base)' },
  { code: '15', label: 'Seed collection (active)' },
  { code: '20', label: 'Field collection' },
  { code: '30', label: 'In vitro collection' },
  { code: '40', label: 'Cryopreserved collection' },
  { code: '50', label: 'DNA collection' },
  { code: '60', label: 'Pollen collection' },
  { code: '80', label: 'Herbarium' },
  { code: '90', label: 'Other' },
  { code: '99', label: 'Unknown' },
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
    const body = (await response.json().catch(() => null)) as GermplasmApiErrorBody | null;
    const code = body?.error?.code ?? 'transport_error';
    const message = body?.error?.message ?? `HTTP ${response.status}`;
    throw new GermplasmApiError(code, message, response.status);
  }
  try {
    return (await response.json()) as T;
  } catch {
    throw new GermplasmApiError('transport_error', 'Cell returned an unreadable response body.', response.status);
  }
}

/**
 * Retry classification for a create, expressed as the ambiguous-vs-definitive
 * distinction that governs create-identity retention.
 *
 * Ambiguous/transient transport outcomes — the create may or may not have
 * committed, so the pending identity MUST be preserved and the retry must
 * reuse it: gateway unreachable (`502`), store not ready (`503`), an explicit
 * `not_ready` code, a response body that could not be read
 * (`transport_error`), and a fetch-level `TypeError`.
 *
 * Everything else is a definitive application rejection with a known outcome,
 * so the identity is cleared: `422 invalid_input` (including a reused
 * accession number), `409 idempotency_conflict`, `401 unauthorized`,
 * `403 tenant_scope`, `429 rate_limited`, and every other 4xx. Those must NOT
 * be widened into "retryable" — a retry after them would reuse an identity the
 * server has already definitively rejected.
 *
 * HTTP status is authoritative for 4xx. An intermediary (ingress, WAF, service
 * mesh) can answer a definitively rejected create with an HTML or empty body,
 * which `request()` cannot parse, so the code degrades to the
 * `transport_error` fallback. That degraded code must not override the status:
 * the rejection is definitive whatever the body looked like. Only the
 * unreadable *2xx* case, where the status itself carries no verdict, stays
 * ambiguous.
 *
 * `502` is listed by status as well as by the `transport_error` fallback so an
 * unavailable upstream gateway stays retryable even when an intermediary
 * returns a structured error body (`bad_gateway`) instead of an unreadable
 * one. This matches the shared retry convention in `shared/lib/api-errors.ts`
 * (`retryableStatusCodes: [408, 429, 500, 502, 503, 504]`); `429` is
 * deliberately not adopted here because the cell contract gives `rate_limited`
 * its own identity-keyed budget semantics.
 */
export function isRetryableGermplasmError(error: unknown): boolean {
  if (error instanceof GermplasmApiError) {
    if (error.status >= 400 && error.status < 500) return false;
    return (
      error.status === 502 ||
      error.status === 503 ||
      error.code === 'transport_error' ||
      error.code === 'not_ready'
    );
  }
  return error instanceof TypeError;
}

function errorMessageForCode(code: string, fallback: string): string {
  switch (code) {
    case 'idempotency_conflict':
      return 'The same idempotency key was already used with a different payload.';
    case 'invalid_input':
      return 'One or more fields are not valid — check the accession number, taxonomy, ISO3 country, YYYYMMDD date, MCPD codes, or pedigree refs.';
    case 'unauthorized':
      return 'Your session is not authorized for this operation.';
    case 'tenant_scope':
      return 'This accession does not belong to your tenant scope.';
    case 'not_writer':
      return 'This cell instance is not the writer for your tenant — try the home shard.';
    case 'rate_limited':
      return 'Registration rate budget exhausted for this identity — retry in the next window.';
    case 'not_ready':
      return 'Germplasm store is not ready — retry shortly.';
    case 'not_found':
      return 'No accession with that number or id exists for this tenant.';
    default:
      return fallback;
  }
}

export function formatGermplasmApiError(error: unknown): string {
  if (error instanceof GermplasmApiError) return errorMessageForCode(error.code, error.message);
  return error instanceof Error ? error.message : 'Failed to complete germplasm operation.';
}

export async function createGermplasmAccession(
  input: CreateGermplasmAccessionInput,
): Promise<GermplasmAccession> {
  const trimmedList = (values?: string[]) =>
    values?.map((v) => v.trim()).filter((v) => v.length > 0);
  const payload = {
    accessionNumber: input.accessionNumber.trim(),
    accessionName: input.accessionName?.trim() || undefined,
    genus: input.genus.trim(),
    species: input.species.trim(),
    subtaxa: input.subtaxa?.trim() || undefined,
    instituteCode: input.instituteCode?.trim() || undefined,
    originCountry: input.originCountry?.trim() || undefined,
    acquisitionDate: input.acquisitionDate?.trim() || undefined,
    biologicalStatus: input.biologicalStatus?.trim() || undefined,
    storageType: input.storageType?.trim() || undefined,
    pedigreeRefs: trimmedList(input.pedigreeRefs),
  };
  const identity = createIdentities.get('germplasm-accession', payload);
  try {
    const result = await request<GermplasmAccession>(ACCESSIONS_URL, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ ...payload, ...identity }),
    });
    createIdentities.clear('germplasm-accession', payload);
    return result;
  } catch (error) {
    if (!isRetryableGermplasmError(error)) createIdentities.clear('germplasm-accession', payload);
    throw error;
  }
}

export async function listGermplasmAccessions(
  options: { search?: string; genus?: string; species?: string; originCountry?: string; page?: number; pageSize?: number } = {},
): Promise<GermplasmAccessionList> {
  const params = new URLSearchParams();
  if (options.search) params.set('search', options.search);
  if (options.genus) params.set('genus', options.genus);
  if (options.species) params.set('species', options.species);
  if (options.originCountry) params.set('originCountry', options.originCountry);
  if (options.page !== undefined) params.set('page', String(options.page));
  if (options.pageSize !== undefined) params.set('pageSize', String(options.pageSize));
  const q = params.toString() ? `?${params.toString()}` : '';
  return request<GermplasmAccessionList>(`${ACCESSIONS_URL}${q}`, { method: 'GET' });
}

export interface GermplasmFilterValues {
  genus: string[];
  species: string[];
  origins: string[];
  institutes: string[];
}

/**
 * Tenant-scoped distinct value lists backing discovery filter controls.
 * Sorted and deduplicated by the cell from the tenant's own rows only.
 */
export async function getGermplasmFilterValues(): Promise<GermplasmFilterValues> {
  return request<GermplasmFilterValues>(`${ACCESSIONS_URL}/filters`, { method: 'GET' });
}

export async function getGermplasmAccession(publicId: string): Promise<GermplasmAccession> {
  return request<GermplasmAccession>(`${ACCESSIONS_URL}/${encodeURIComponent(publicId)}`, {
    method: 'GET',
  });
}

export async function getGermplasmAccessionByNumber(
  accessionNumber: string,
): Promise<GermplasmAccession> {
  return request<GermplasmAccession>(
    `${ACCESSIONS_URL}/by-number/${encodeURIComponent(accessionNumber)}`,
    { method: 'GET' },
  );
}
