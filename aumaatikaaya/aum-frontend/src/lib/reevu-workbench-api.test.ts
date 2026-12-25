import { afterEach, describe, expect, it, vi } from 'vitest'

import {
  buildReevuWorkbenchProjectionPayload,
  listReevuCaseFiles,
  recordReevuApprovalExecution,
} from './reevu-workbench-api'
import { buildReevuWorkbenchState, type ReevuWorkbenchMessage } from './reevu-workbench'

function messages(): ReevuWorkbenchMessage[] {
  return [
    {
      id: 'u1',
      role: 'user',
      content: 'Validate this recommendation.',
      timestamp: new Date('2026-07-04T08:00:00Z'),
    },
    {
      id: 'a1',
      role: 'assistant',
      content: 'This needs approval.',
      timestamp: new Date('2026-07-04T08:01:00Z'),
      metadata: {
        run_events: [
          {
            type: 'reevu_run',
            request_id: 'req-1',
            run_id: 'run-1',
            event_id: 'evt-approval-1',
            event: 'approval.requested',
            status: 'required',
            title: 'Human approval gate',
            tool_name: 'calculate_breeding_value',
            tool_display_name: 'gblup.compute',
            authority_level: 'canonical_reevu_trusted_surface',
            trust_state: 'requires_review',
            approval_id: 'run-1:calculate_breeding_value',
            approval_kind: 'policy_sensitive_recommendation',
            approval_status: 'pending_review',
            approval_reason: 'High-impact compute-backed recommendation requires review.',
            records_touched: 12,
          },
        ],
        evidence_envelope: {
          claims: [],
          claim_traces: [],
          evidence_refs: [{ source_type: 'database', entity_id: 'TRIAL-1' }],
          calculation_steps: [],
          uncertainty: { confidence: 0.7, missing_data: [] },
          missing_evidence_signals: [],
          policy_flags: [],
        },
        retrieval_audit: { services: ['trial_search_service'], tables: ['trials'], entities: {} },
        plan_execution_summary: {
          plan_id: 'plan-1',
          is_compound: false,
          domains_involved: ['breeding'],
          total_steps: 1,
          steps: [],
        },
      },
    },
  ]
}

describe('buildReevuWorkbenchProjectionPayload', () => {
  it('serializes the workbench state into the backend case-file projection contract', () => {
    const conversation = messages()
    const state = buildReevuWorkbenchState(conversation)
    const payload = buildReevuWorkbenchProjectionPayload(state, conversation)

    expect(payload?.case_file).toMatchObject({
      id: 'reevu-case-run-1',
      message_count: 2,
      decision_count: 1,
    })
    expect(payload?.messages[0]).toMatchObject({
      id: 'u1',
      role: 'user',
      timestamp: '2026-07-04T08:00:00.000Z',
    })
    expect(payload?.approval_gates[0]).toMatchObject({
      id: 'run-1:calculate_breeding_value',
      trust_state: 'requires_review',
      tool_display_name: 'gblup.compute',
      tool_name: 'calculate_breeding_value',
      authority_level: 'canonical_reevu_trusted_surface',
      records_touched: 12,
      run_id: 'run-1',
      event_id: 'evt-approval-1',
    })
    expect(payload?.evidence_envelope?.evidence_refs).toHaveLength(1)
    expect(payload?.retrieval_audit).toEqual({ services: ['trial_search_service'], tables: ['trials'], entities: {} })
  })
})

describe('REEVU workbench API helpers', () => {
  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('lists case files with server-side filters', async () => {
    const fetchSpy = vi.spyOn(globalThis, 'fetch').mockResolvedValue({
      ok: true,
      json: async () => [],
    } as Response)

    await listReevuCaseFiles({
      token: 'token-1',
      search: 'yield',
      status: 'requires_review',
      trustState: 'trusted',
    })

    const [url, init] = fetchSpy.mock.calls[0]
    expect(String(url)).toContain('/api/v2/chat/workbench/cases?')
    expect(String(url)).toContain('search=yield')
    expect(String(url)).toContain('status=requires_review')
    expect(String(url)).toContain('trust_state=trusted')
    expect(init).toMatchObject({
      headers: {
        Authorization: 'Bearer token-1',
        'Content-Type': 'application/json',
      },
    })
  })

  it('records approval execution receipts with idempotency keys', async () => {
    const fetchSpy = vi.spyOn(globalThis, 'fetch').mockResolvedValue({
      ok: true,
      json: async () => ({ execution_status: 'blocked' }),
    } as Response)

    await recordReevuApprovalExecution({
      approvalId: 'approval-1',
      token: 'token-1',
      action: 'execute',
      idempotencyKey: 'approval-1-execute',
      rollbackStrategy: 'No mutation performed.',
    })

    const [url, init] = fetchSpy.mock.calls[0]
    expect(String(url)).toContain('/api/v2/chat/workbench/approvals/approval-1/execution')
    expect(init).toMatchObject({ method: 'POST' })
    expect(JSON.parse(String(init?.body))).toMatchObject({
      action: 'execute',
      idempotency_key: 'approval-1-execute',
      rollback_strategy: 'No mutation performed.',
    })
  })
})
