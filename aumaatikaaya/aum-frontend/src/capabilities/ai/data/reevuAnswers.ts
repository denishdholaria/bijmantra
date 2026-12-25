import { authBearerHeader } from '@/platform/auth/current-token';
import { devIdentityHeaders } from '@/config';

/**
 * Frozen retrieval cell contract client (OpenAPI `retrieval-v1.json`).
 *
 * Purpose: the only path the AI organ uses for REEVU evidence answers. It
 * speaks the Rust boundary contract exactly — `POST /api/v2/reevu/answers`
 * with `{question}`, `GET /api/v2/reevu/answers/{answerId}` for read-back —
 * and discriminates the three versioned answer shapes on
 * `meta.schemaVersion` (`reevu-answer-1` seedlot, `reevu-answer-2` composed
 * trial/observation, `reevu-answer-3` selection evidence). Attaches the verified OIDC bearer token when Keycloak
 * is active and opt-in dev identity headers only when both
 * `VITE_DEV_TENANT_ID` and `VITE_DEV_ACTOR_ID` are set (mirroring the
 * gateway's `BIJMANTRA_DEV_TRUST_HEADERS=1`).
 *
 * Non-responsibilities: no workbench/chat runtime, no `apiClient`/`lib/api`,
 * no cache ownership (TanStack Query owns cache in the organ), no question
 * guessing (unparseable questions are 422 upstream), no interpretation of
 * evidence beyond display.
 *
 * Invariants preserved: answers are retrieval-owned derivations; evidence
 * items carry source cell type, endpoint, schema, and response digest;
 * cross-cell refs stay opaque; reads are tenant-gated.
 */

export interface ReevuAnswerMeta {
  cellType: string;
  schemaVersion: string;
  queryDigest: string;
  producedAtSecs: number;
  producerInstance: string;
}

export interface SeedlotEvidenceLink {
  evidenceId: string;
  publicId: string;
  sourceCellType: string;
  sourceEndpoint: string;
  sourceSchema: string;
  sequence: number;
  quantityScaled: number;
  unit: string;
  adjustmentType: string;
  responseDigest: string;
}

export interface SeedlotAnswer {
  answerId: string;
  question: string;
  answer: string;
  evidence: SeedlotEvidenceLink[];
  meta: ReevuAnswerMeta;
}

export type CompositionEvidenceKind = 'trial' | 'study' | 'observation' | 'variable';

export interface CompositionEvidenceItem {
  evidenceId: string;
  kind: CompositionEvidenceKind;
  publicId: string;
  code: string;
  name?: string;
  sourceCellType: string;
  sourceEndpoint: string;
  sourceSchema: string;
  responseDigest: string;
  trialCode?: string;
  unitCode?: string;
  value?: string;
  observedAt?: string;
  variableCode?: string;
  variableName?: string;
  variableStatus?: string;
}

export interface CompositionAnswer {
  answerId: string;
  question: string;
  answer: string;
  trialCode: string;
  evidence: CompositionEvidenceItem[];
  meta: ReevuAnswerMeta;
}

export type SelectionEvidenceKind =
  | 'verdict'
  | 'cross'
  | 'accession'
  | 'trial'
  | 'study'
  | 'observation'
  | 'variable';

export interface SelectionEvidenceItem {
  evidenceId: string;
  kind: SelectionEvidenceKind;
  publicId: string;
  code: string;
  name?: string;
  sourceCellType: string;
  sourceEndpoint: string;
  sourceSchema: string;
  responseDigest: string;
  unresolved: boolean;
  decision?: string;
  subjectRef?: string;
  trialRef?: string;
  notes?: string;
  projectRef?: string;
  femaleParent?: string;
  maleParent?: string;
  genus?: string;
  species?: string;
  trialCode?: string;
  unitCode?: string;
  value?: string;
  observedAt?: string;
  variableRef?: string;
  variableCode?: string;
  variableName?: string;
  variableStatus?: string;
}

export interface SelectionAnswer {
  answerId: string;
  question: string;
  answer: string;
  verdictCode: string;
  evidence: SelectionEvidenceItem[];
  meta: ReevuAnswerMeta;
}

export type ReevuAnswer = SeedlotAnswer | CompositionAnswer | SelectionAnswer;

export function isCompositionAnswer(answer: ReevuAnswer): answer is CompositionAnswer {
  return answer.meta.schemaVersion === 'reevu-answer-2';
}

export function isSelectionAnswer(answer: ReevuAnswer): answer is SelectionAnswer {
  return answer.meta.schemaVersion === 'reevu-answer-3';
}

export interface ReevuApiErrorBody {
  success: false;
  error: { code: string; message: string };
}

export class ReevuApiError extends Error {
  readonly code: string;
  readonly status: number;
  /** Echoed or server-minted correlation id, when the transport exposes it. */
  readonly requestId: string | null;
  constructor(code: string, message: string, status: number, requestId: string | null) {
    super(message);
    this.name = 'ReevuApiError';
    this.code = code;
    this.status = status;
    this.requestId = requestId;
  }
}

const ANSWERS_URL = '/api/v2/reevu/answers';

async function request<T>(url: string, init: RequestInit): Promise<{ data: T; requestId: string | null }> {
  const headers: Record<string, string> = {
    accept: 'application/json',
    ...devIdentityHeaders(),
    ...(init.headers as Record<string, string> | undefined),
  };
  const authorization = authBearerHeader();
  if (authorization) headers.authorization = authorization;
  const response = await fetch(url, { ...init, headers });
  const requestId = response.headers.get('x-request-id');
  if (!response.ok) {
    const body = (await response.json().catch(() => null)) as ReevuApiErrorBody | null;
    const code = body?.error?.code ?? 'transport_error';
    const message = body?.error?.message ?? `HTTP ${response.status}`;
    throw new ReevuApiError(code, message, response.status, requestId);
  }
  try {
    return { data: (await response.json()) as T, requestId };
  } catch {
    throw new ReevuApiError('transport_error', 'Retrieval returned an unreadable response body.', response.status, requestId);
  }
}

export function isRetryableReevuError(error: unknown): boolean {
  if (error instanceof ReevuApiError) {
    return error.status === 503 || error.code === 'transport_error' || error.code === 'not_ready';
  }
  return error instanceof TypeError;
}

function errorMessageForCode(code: string, fallback: string): string {
  switch (code) {
    case 'invalid_input':
      return 'This question is outside the supported shapes — use a lot question, a trial-observation question, or a selection-evidence question with an exact code.';
    case 'unauthorized':
      return 'Your session is not authorized for this operation.';
    case 'tenant_scope':
      return 'This answer does not belong to your tenant scope.';
    case 'not_writer':
      return 'This cell instance is not the writer for your tenant.';
    case 'rate_limited':
      return 'Answer rate budget exhausted for this identity — retry in the next window.';
    case 'not_ready':
      return 'Retrieval is not ready — retry shortly.';
    case 'not_found':
      return 'No answer with that id exists for this tenant.';
    case 'storage_unavailable':
      return 'Upstream evidence could not be read — the answer path failed closed rather than guessing.';
    default:
      return fallback;
  }
}

export function formatReevuApiError(error: unknown): string {
  if (error instanceof ReevuApiError) return errorMessageForCode(error.code, error.message);
  return error instanceof Error ? error.message : 'Failed to complete retrieval.';
}

export async function askReevu(question: string): Promise<{ answer: ReevuAnswer; requestId: string | null }> {
  const { data, requestId } = await request<ReevuAnswer>(ANSWERS_URL, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ question }),
  });
  return { answer: data, requestId };
}

export async function getReevuAnswer(answerId: string): Promise<{ answer: ReevuAnswer; requestId: string | null }> {
  const { data, requestId } = await request<ReevuAnswer>(`${ANSWERS_URL}/${encodeURIComponent(answerId)}`, {
    method: 'GET',
  });
  return { answer: data, requestId };
}
