import { API_URL } from '@/config'
import type {
  ReevuApprovalGate,
  ReevuApprovalGateServerState,
  ReevuWorkbenchMessage,
  ReevuWorkbenchState,
} from '@/lib/reevu-workbench'

export type ReevuApprovalDecisionAction = 'reviewed' | 'approved' | 'rejected' | 'escalated'

export interface ReevuCaseFileServer {
  id: number
  organization_id?: number
  external_case_id: string
  title: string
  status: string
  latest_user_message?: string | null
  message_count: number
  run_count: number
  evidence_snapshot_count: number
  artifact_count: number
  decision_count: number
  run_ids?: string[]
  domains?: string[]
  summary_metadata?: Record<string, unknown> | null
  updated_at: string
  created_at?: string
}

export interface ReevuApprovalGateServer extends ReevuApprovalGateServerState {
  id: number
  case_file_id: number | null
  kind: string
  title: string
  reason: string
  trust_state: string
  tool_display_name: string | null
  tool_name: string | null
  authority_level: string | null
  records_touched: number | null
  run_id: string | null
  event_id: string | null
  requested_by_user_id: number | null
  decided_by_user_id: number | null
}

export interface ReevuWorkbenchSyncResponse {
  case_file: ReevuCaseFileServer
  approval_gates: ReevuApprovalGateServer[]
}

export interface ReevuCaseMessageServer {
  id: number
  message_id: string
  role: string
  content: string
  occurred_at: string | null
  message_metadata: Record<string, unknown> | null
  created_at: string
}

export interface ReevuRunEventJournalServer {
  id: number
  run_id: string | null
  event_id: string
  event: string
  status: string
  title: string | null
  detail: string | null
  stage: string | null
  tool_name: string | null
  tool_display_name: string | null
  connector_id: string | null
  authority_level: string | null
  trust_state: string | null
  duration_ms: number | null
  records_touched: number | null
  event_payload: Record<string, unknown> | null
  emitted_at: string | null
  created_at: string
}

export interface ReevuCaseArtifactServer {
  id: number
  artifact_id: string
  kind: string
  title: string
  trust_state: string
  detail: string
  source: string
  artifact_metadata: Record<string, unknown> | null
  created_at: string
}

export interface ReevuArtifactIngestionServer {
  id: number
  artifact_id: string
  ingestion_id: string
  kind: string
  file_name: string | null
  mime_type: string | null
  size_bytes: number | null
  source: string
  trust_state: string
  ingestion_status: string
  authority_state: string
  content_hash: string | null
  summary: Record<string, unknown> | null
  artifact_metadata: Record<string, unknown> | null
  created_at: string
}

export interface ReevuEvidenceSnapshotServer {
  id: number
  snapshot_id: string
  trust_state: string
  evidence_envelope: Record<string, unknown>
  retrieval_audit: Record<string, unknown> | null
  plan_execution_summary: Record<string, unknown> | null
  created_by_message_id: string | null
  created_at: string
}

export interface ReevuApprovalDecisionServer {
  id: number
  approval_gate_id: number
  action: string
  rationale: string | null
  decision_metadata: Record<string, unknown> | null
  created_at: string
}

export interface ReevuApprovalExecutionReceiptServer {
  id: number
  approval_gate_id: number
  case_file_id: number | null
  action: string
  execution_status: string
  idempotency_key: string
  rollback_strategy: string | null
  execution_payload: Record<string, unknown> | null
  receipt_metadata: Record<string, unknown> | null
  created_at: string
}

export interface ReevuPlaybookDefinitionServer {
  id: string
  title: string
  description: string
  lanes: string[]
  trigger_hint: string
  trust_state: string
  steps: Array<Record<string, unknown>>
}

export interface ReevuPlaybookRunServer {
  id: number
  playbook_run_id: string
  playbook_id: string
  title: string
  status: string
  trigger_hint: string | null
  trust_state: string
  lanes: string[]
  steps: Array<Record<string, unknown>>
  created_at: string
}

export interface ReevuConnectorToolServer {
  id: number
  connector_id: string
  display_name: string
  category: string
  description: string
  authority_level: string
  trust_state: string
  permissions: string[]
  audit_event: string
  health_status: string
  capability_id: string
  owner_domain: string
  lifecycle_state: string
  enabled: boolean
  connector_metadata: Record<string, unknown> | null
}

export interface ReevuExpertLaneServer {
  id: number
  lane_id: string
  label: string
  description: string | null
  status: string
  trust_state: string
  evidence_count: number
  services: string[]
  missing_reason: string | null
  lane_payload: Record<string, unknown> | null
}

export interface ReevuTrustPromotionReviewServer {
  id: number
  surface_id: string
  surface_name: string
  from_state: string
  requested_state: string
  status: string
  audit_summary: string | null
  evidence_requirements: Array<Record<string, unknown>>
  docs_required: string[]
  runtime_evidence: Record<string, unknown> | null
  created_at: string
}

export interface ReevuCaseDossierServer {
  case_file: ReevuCaseFileServer
  messages: ReevuCaseMessageServer[]
  run_events: ReevuRunEventJournalServer[]
  artifacts: ReevuCaseArtifactServer[]
  artifact_ingestions: ReevuArtifactIngestionServer[]
  evidence_snapshots: ReevuEvidenceSnapshotServer[]
  approval_gates: ReevuApprovalGateServer[]
  approval_decisions: ReevuApprovalDecisionServer[]
  approval_execution_receipts: ReevuApprovalExecutionReceiptServer[]
  playbook_runs: ReevuPlaybookRunServer[]
  expert_lanes: ReevuExpertLaneServer[]
  connector_tools: ReevuConnectorToolServer[]
  trust_reviews: ReevuTrustPromotionReviewServer[]
  summary: Record<string, unknown>
}

function authHeaders(token: string): HeadersInit {
  return {
    Authorization: `Bearer ${token}`,
    'Content-Type': 'application/json',
  }
}

function authOnlyHeaders(token: string): HeadersInit {
  return {
    Authorization: `Bearer ${token}`,
  }
}

function workbenchUrl(path: string): string {
  return `${API_URL}/api/v2/chat/workbench${path}`
}

function serializeMessage(message: ReevuWorkbenchMessage) {
  return {
    id: message.id,
    role: message.role,
    content: message.content,
    timestamp: message.timestamp.toISOString(),
    metadata: message.metadata ?? null,
  }
}

function serializeApprovalGate(gate: ReevuApprovalGate) {
  return {
    id: gate.id,
    kind: gate.kind,
    title: gate.title,
    status: gate.status,
    reason: gate.reason,
    trust_state: gate.trustState,
    tool_display_name: gate.toolDisplayName ?? null,
    tool_name: gate.toolName ?? null,
    authority_level: gate.authorityLevel ?? null,
    records_touched: gate.recordsTouched ?? null,
    run_id: gate.runId ?? null,
    event_id: gate.eventId ?? null,
  }
}

export function buildReevuWorkbenchProjectionPayload(
  state: ReevuWorkbenchState,
  messages: ReevuWorkbenchMessage[],
) {
  if (!state.caseFile) {
    return null
  }

  return {
    case_file: {
      id: state.caseFile.id,
      title: state.caseFile.title,
      status: state.caseFile.status,
      message_count: state.caseFile.messageCount,
      run_count: state.caseFile.runCount,
      evidence_snapshot_count: state.caseFile.evidenceSnapshotCount,
      artifact_count: state.caseFile.artifactCount,
      decision_count: state.caseFile.decisionCount,
      updated_at: state.caseFile.updatedAt,
    },
    messages: messages.map(serializeMessage),
    run_events: state.runEvents,
    artifacts: state.artifacts.map(artifact => ({
      id: artifact.id,
      kind: artifact.kind,
      title: artifact.title,
      trust_state: artifact.trustState,
      detail: artifact.detail,
      source: artifact.source,
      metadata: null,
    })),
    approval_gates: state.approvalGates.map(serializeApprovalGate),
    domain_lanes: state.domainLanes.map(lane => ({
      id: lane.id,
      label: lane.label,
      status: lane.status,
      trust_state: lane.trustState,
      evidence_count: lane.evidenceCount,
      services: lane.services,
      missing_reason: lane.missingReason ?? null,
    })),
    evidence_envelope: state.latestAssistant?.metadata?.evidence_envelope ?? null,
    retrieval_audit: state.latestAssistant?.metadata?.retrieval_audit ?? null,
    plan_execution_summary: state.latestAssistant?.metadata?.plan_execution_summary ?? null,
  }
}

export async function syncReevuWorkbenchProjection({
  state,
  messages,
  token,
  signal,
}: {
  state: ReevuWorkbenchState
  messages: ReevuWorkbenchMessage[]
  token: string
  signal?: AbortSignal
}): Promise<ReevuWorkbenchSyncResponse | null> {
  const payload = buildReevuWorkbenchProjectionPayload(state, messages)
  if (!payload) {
    return null
  }

  const response = await fetch(workbenchUrl(`/cases/${encodeURIComponent(payload.case_file.id)}`), {
    method: 'PUT',
    headers: authHeaders(token),
    body: JSON.stringify(payload),
    signal,
  })

  if (!response.ok) {
    throw new Error(`REEVU case sync failed with status ${response.status}`)
  }

  return response.json()
}

export async function listReevuCaseFiles({
  token,
  search,
  status,
  trustState,
  limit = 50,
  signal,
}: {
  token: string
  search?: string
  status?: string
  trustState?: string
  limit?: number
  signal?: AbortSignal
}): Promise<ReevuCaseFileServer[]> {
  const params = new URLSearchParams({ limit: String(limit) })
  if (search?.trim()) params.set('search', search.trim())
  if (status && status !== 'all') params.set('status', status)
  if (trustState && trustState !== 'all') params.set('trust_state', trustState)

  const response = await fetch(workbenchUrl(`/cases?${params.toString()}`), {
    headers: authHeaders(token),
    signal,
  })

  if (!response.ok) {
    throw new Error(`REEVU case list failed with status ${response.status}`)
  }

  return response.json()
}

export async function getReevuCaseDossier({
  token,
  caseId,
  signal,
}: {
  token: string
  caseId: string
  signal?: AbortSignal
}): Promise<ReevuCaseDossierServer> {
  const response = await fetch(workbenchUrl(`/cases/${encodeURIComponent(caseId)}/dossier`), {
    headers: authHeaders(token),
    signal,
  })

  if (!response.ok) {
    throw new Error(`REEVU case dossier failed with status ${response.status}`)
  }

  return response.json()
}

export async function ingestReevuArtifact({
  token,
  caseId,
  artifact,
}: {
  token: string
  caseId: string
  artifact: {
    artifact_id: string
    kind: string
    file_name?: string | null
    mime_type?: string | null
    size_bytes?: number | null
    source?: 'user' | 'reevu' | 'system'
    content_hash?: string | null
    metadata?: Record<string, unknown> | null
  }
}): Promise<ReevuArtifactIngestionServer> {
  const response = await fetch(workbenchUrl(`/cases/${encodeURIComponent(caseId)}/artifacts/ingest`), {
    method: 'POST',
    headers: authHeaders(token),
    body: JSON.stringify(artifact),
  })

  if (!response.ok) {
    throw new Error(`REEVU artifact ingestion failed with status ${response.status}`)
  }

  return response.json()
}

export async function uploadReevuArtifactFile({
  token,
  caseId,
  file,
}: {
  token: string
  caseId: string
  file: File
}): Promise<ReevuArtifactIngestionServer> {
  const form = new FormData()
  form.append('file', file)

  const response = await fetch(workbenchUrl(`/cases/${encodeURIComponent(caseId)}/artifacts/upload`), {
    method: 'POST',
    headers: authOnlyHeaders(token),
    body: form,
  })

  if (!response.ok) {
    throw new Error(`REEVU artifact upload failed with status ${response.status}`)
  }

  return response.json()
}

export async function listReevuConnectors({ token }: { token: string }): Promise<ReevuConnectorToolServer[]> {
  const response = await fetch(workbenchUrl('/connectors'), {
    headers: authHeaders(token),
  })

  if (!response.ok) {
    throw new Error(`REEVU connector registry failed with status ${response.status}`)
  }

  return response.json()
}

export async function listReevuPlaybooks({ token }: { token: string }): Promise<ReevuPlaybookDefinitionServer[]> {
  const response = await fetch(workbenchUrl('/playbooks'), {
    headers: authHeaders(token),
  })

  if (!response.ok) {
    throw new Error(`REEVU playbook registry failed with status ${response.status}`)
  }

  return response.json()
}

export async function startReevuPlaybookRun({
  token,
  caseId,
  playbookId,
}: {
  token: string
  caseId: string
  playbookId: string
}): Promise<ReevuPlaybookRunServer> {
  const response = await fetch(
    workbenchUrl(`/cases/${encodeURIComponent(caseId)}/playbooks/${encodeURIComponent(playbookId)}/runs`),
    {
      method: 'POST',
      headers: authHeaders(token),
    },
  )

  if (!response.ok) {
    throw new Error(`REEVU playbook start failed with status ${response.status}`)
  }

  return response.json()
}

export async function recordReevuApprovalExecution({
  approvalId,
  token,
  action,
  idempotencyKey,
  rollbackStrategy,
  payload,
}: {
  approvalId: string
  token: string
  action: 'execute' | 'queue' | 'block' | 'rollback'
  idempotencyKey: string
  rollbackStrategy?: string
  payload?: Record<string, unknown>
}): Promise<ReevuApprovalExecutionReceiptServer> {
  const response = await fetch(workbenchUrl(`/approvals/${encodeURIComponent(approvalId)}/execution`), {
    method: 'POST',
    headers: authHeaders(token),
    body: JSON.stringify({
      action,
      idempotency_key: idempotencyKey,
      rollback_strategy: rollbackStrategy ?? null,
      payload: payload ?? null,
      metadata: {
        source: 'reevu_workbench_panel',
      },
    }),
  })

  if (!response.ok) {
    throw new Error(`REEVU approval execution failed with status ${response.status}`)
  }

  return response.json()
}

export async function requestReevuTrustReview({
  token,
  surfaceId,
  surfaceName,
  fromState,
  requestedState,
  runtimeEvidence,
}: {
  token: string
  surfaceId: string
  surfaceName: string
  fromState: string
  requestedState: string
  runtimeEvidence?: Record<string, unknown>
}): Promise<ReevuTrustPromotionReviewServer> {
  const response = await fetch(workbenchUrl('/trust-reviews'), {
    method: 'POST',
    headers: authHeaders(token),
    body: JSON.stringify({
      surface_id: surfaceId,
      surface_name: surfaceName,
      from_state: fromState,
      requested_state: requestedState,
      runtime_evidence: runtimeEvidence ?? null,
    }),
  })

  if (!response.ok) {
    throw new Error(`REEVU trust review failed with status ${response.status}`)
  }

  return response.json()
}

export async function recordReevuApprovalDecision({
  approvalId,
  action,
  rationale,
  token,
}: {
  approvalId: string
  action: ReevuApprovalDecisionAction
  rationale?: string
  token: string
}): Promise<ReevuApprovalGateServer> {
  const response = await fetch(workbenchUrl(`/approvals/${encodeURIComponent(approvalId)}/decision`), {
    method: 'POST',
    headers: authHeaders(token),
    body: JSON.stringify({
      action,
      rationale: rationale ?? null,
      metadata: {
        source: 'reevu_workbench_panel',
      },
    }),
  })

  if (!response.ok) {
    throw new Error(`REEVU approval decision failed with status ${response.status}`)
  }

  return response.json()
}
