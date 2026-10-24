"""Schemas for REEVU workbench persistence and approval workflows."""

from __future__ import annotations

from datetime import datetime
from typing import Any, Literal

from pydantic import BaseModel, ConfigDict, Field


JsonDict = dict[str, Any]


class ReevuWorkbenchMessageIn(BaseModel):
    model_config = ConfigDict(extra="ignore")

    id: str = Field(min_length=1, max_length=255)
    role: Literal["user", "assistant", "system"]
    content: str
    timestamp: datetime | None = None
    metadata: JsonDict | None = None


class ReevuWorkbenchCaseFileIn(BaseModel):
    model_config = ConfigDict(extra="ignore")

    id: str = Field(min_length=1, max_length=255)
    title: str = Field(min_length=1, max_length=255)
    status: Literal["open", "completed", "requires_review", "failed"] = "open"
    message_count: int = Field(default=0, ge=0)
    run_count: int = Field(default=0, ge=0)
    evidence_snapshot_count: int = Field(default=0, ge=0)
    artifact_count: int = Field(default=0, ge=0)
    decision_count: int = Field(default=0, ge=0)
    updated_at: datetime | None = None


class ReevuWorkbenchArtifactIn(BaseModel):
    model_config = ConfigDict(extra="ignore")

    id: str = Field(min_length=1, max_length=255)
    kind: str = Field(min_length=1, max_length=64)
    title: str = Field(min_length=1, max_length=255)
    trust_state: str = Field(min_length=1, max_length=64)
    detail: str
    source: str = Field(min_length=1, max_length=64)
    metadata: JsonDict | None = None


class ReevuWorkbenchApprovalGateIn(BaseModel):
    model_config = ConfigDict(extra="ignore")

    id: str = Field(min_length=1, max_length=320)
    kind: str = Field(min_length=1, max_length=64)
    title: str = Field(min_length=1, max_length=255)
    status: str = Field(default="pending_review", max_length=32)
    reason: str
    trust_state: str = Field(default="requires_review", max_length=64)
    tool_display_name: str | None = Field(default=None, max_length=255)
    tool_name: str | None = Field(default=None, max_length=255)
    authority_level: str | None = Field(default=None, max_length=255)
    records_touched: int | None = Field(default=None, ge=0)
    run_id: str | None = Field(default=None, max_length=255)
    event_id: str | None = Field(default=None, max_length=255)


class ReevuWorkbenchDomainLaneIn(BaseModel):
    model_config = ConfigDict(extra="ignore")

    id: str
    label: str
    status: str
    trust_state: str
    evidence_count: int = Field(default=0, ge=0)
    services: list[str] = Field(default_factory=list)
    missing_reason: str | None = None


class ReevuWorkbenchProjectionIn(BaseModel):
    model_config = ConfigDict(extra="ignore")

    case_file: ReevuWorkbenchCaseFileIn
    messages: list[ReevuWorkbenchMessageIn] = Field(default_factory=list)
    run_events: list[JsonDict] = Field(default_factory=list)
    artifacts: list[ReevuWorkbenchArtifactIn] = Field(default_factory=list)
    approval_gates: list[ReevuWorkbenchApprovalGateIn] = Field(default_factory=list)
    domain_lanes: list[ReevuWorkbenchDomainLaneIn] = Field(default_factory=list)
    evidence_envelope: JsonDict | None = None
    retrieval_audit: JsonDict | None = None
    plan_execution_summary: JsonDict | None = None


class ReevuCaseFileResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    organization_id: int
    external_case_id: str
    title: str
    status: str
    latest_user_message: str | None
    message_count: int
    run_count: int
    evidence_snapshot_count: int
    artifact_count: int
    decision_count: int
    run_ids: list[str]
    domains: list[str]
    summary_metadata: JsonDict | None
    updated_by_user_id: int | None
    closed_at: datetime | None
    created_at: datetime
    updated_at: datetime


class ReevuCaseMessageResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    organization_id: int
    case_file_id: int
    message_id: str
    role: str
    content: str
    occurred_at: datetime | None
    message_metadata: JsonDict | None
    created_at: datetime
    updated_at: datetime


class ReevuCaseArtifactResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    organization_id: int
    case_file_id: int
    artifact_id: str
    kind: str
    title: str
    trust_state: str
    detail: str
    source: str
    artifact_metadata: JsonDict | None
    created_at: datetime
    updated_at: datetime


class ReevuCaseEvidenceSnapshotResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    organization_id: int
    case_file_id: int
    snapshot_id: str
    trust_state: str
    evidence_envelope: JsonDict
    retrieval_audit: JsonDict | None
    plan_execution_summary: JsonDict | None
    created_by_message_id: str | None
    captured_by_user_id: int | None
    created_at: datetime
    updated_at: datetime


class ReevuApprovalGateResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    organization_id: int
    case_file_id: int | None
    approval_id: str
    run_id: str | None
    event_id: str | None
    kind: str
    title: str
    status: str
    reason: str
    trust_state: str
    tool_display_name: str | None
    tool_name: str | None
    authority_level: str | None
    records_touched: int | None
    requested_by_user_id: int | None
    decided_by_user_id: int | None
    decided_at: datetime | None
    decision_rationale: str | None
    decision_metadata: JsonDict | None
    created_at: datetime
    updated_at: datetime


class ReevuApprovalDecisionResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    organization_id: int
    approval_gate_id: int
    action: str
    rationale: str | None
    actor_user_id: int | None
    decision_metadata: JsonDict | None
    created_at: datetime
    updated_at: datetime


class ReevuRunEventJournalResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    organization_id: int
    case_file_id: int | None
    run_id: str | None
    event_id: str
    event: str
    status: str
    title: str | None
    detail: str | None
    stage: str | None
    sequence_index: int | None
    tool_name: str | None
    tool_display_name: str | None
    connector_id: str | None
    authority_level: str | None
    trust_state: str | None
    duration_ms: int | None
    records_touched: int | None
    event_payload: JsonDict | None
    emitted_at: datetime | None
    created_at: datetime
    updated_at: datetime


class ReevuArtifactIngestionRequest(BaseModel):
    model_config = ConfigDict(extra="ignore")

    artifact_id: str = Field(min_length=1, max_length=255)
    kind: str = Field(min_length=1, max_length=64)
    file_name: str | None = Field(default=None, max_length=512)
    mime_type: str | None = Field(default=None, max_length=255)
    size_bytes: int | None = Field(default=None, ge=0)
    source: Literal["user", "reevu", "system"] = "user"
    content_hash: str | None = Field(default=None, max_length=128)
    metadata: JsonDict | None = None


class ReevuArtifactIngestionResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    organization_id: int
    case_file_id: int | None
    artifact_id: str
    ingestion_id: str
    kind: str
    file_name: str | None
    mime_type: str | None
    size_bytes: int | None
    source: str
    trust_state: str
    ingestion_status: str
    authority_state: str
    content_hash: str | None
    summary: JsonDict | None
    artifact_metadata: JsonDict | None
    created_by_user_id: int | None
    created_at: datetime
    updated_at: datetime


class ReevuPlaybookDefinitionResponse(BaseModel):
    id: str
    title: str
    description: str
    lanes: list[str]
    trigger_hint: str
    trust_state: str
    steps: list[JsonDict]


class ReevuPlaybookRunResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    organization_id: int
    case_file_id: int | None
    playbook_run_id: str
    playbook_id: str
    title: str
    status: str
    trigger_hint: str | None
    trust_state: str
    lanes: list[str]
    steps: list[JsonDict]
    started_by_user_id: int | None
    completed_at: datetime | None
    created_at: datetime
    updated_at: datetime


class ReevuConnectorToolResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    organization_id: int
    connector_id: str
    display_name: str
    category: str
    description: str
    authority_level: str
    trust_state: str
    permissions: list[str]
    audit_event: str
    health_status: str
    capability_id: str
    owner_domain: str
    lifecycle_state: str
    enabled: bool
    connector_metadata: JsonDict | None
    created_at: datetime
    updated_at: datetime


class ReevuExpertLaneStateResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    organization_id: int
    case_file_id: int
    lane_id: str
    label: str
    description: str | None
    status: str
    trust_state: str
    evidence_count: int
    services: list[str]
    missing_reason: str | None
    lane_payload: JsonDict | None
    created_at: datetime
    updated_at: datetime


class ReevuTrustPromotionReviewRequest(BaseModel):
    model_config = ConfigDict(extra="ignore")

    surface_id: str = Field(min_length=1, max_length=255)
    surface_name: str = Field(min_length=1, max_length=255)
    from_state: str = Field(min_length=1, max_length=64)
    requested_state: str = Field(min_length=1, max_length=64)
    runtime_evidence: JsonDict | None = None


class ReevuTrustPromotionReviewResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    organization_id: int
    surface_id: str
    surface_name: str
    from_state: str
    requested_state: str
    status: str
    audit_summary: str | None
    evidence_requirements: list[JsonDict]
    docs_required: list[str]
    runtime_evidence: JsonDict | None
    requested_by_user_id: int | None
    decided_by_user_id: int | None
    decided_at: datetime | None
    created_at: datetime
    updated_at: datetime


class ReevuApprovalExecutionRequest(BaseModel):
    model_config = ConfigDict(extra="ignore")

    action: Literal["execute", "queue", "block", "rollback"]
    idempotency_key: str = Field(min_length=8, max_length=255)
    rollback_strategy: str | None = Field(default=None, max_length=4000)
    payload: JsonDict | None = None
    metadata: JsonDict | None = None


class ReevuApprovalExecutionReceiptResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    organization_id: int
    approval_gate_id: int
    case_file_id: int | None
    action: str
    execution_status: str
    idempotency_key: str
    rollback_strategy: str | None
    execution_payload: JsonDict | None
    receipt_metadata: JsonDict | None
    actor_user_id: int | None
    created_at: datetime
    updated_at: datetime


class ReevuCaseDossierResponse(BaseModel):
    case_file: ReevuCaseFileResponse
    messages: list[ReevuCaseMessageResponse]
    run_events: list[ReevuRunEventJournalResponse]
    artifacts: list[ReevuCaseArtifactResponse]
    artifact_ingestions: list[ReevuArtifactIngestionResponse]
    evidence_snapshots: list[ReevuCaseEvidenceSnapshotResponse]
    approval_gates: list[ReevuApprovalGateResponse]
    approval_decisions: list[ReevuApprovalDecisionResponse]
    approval_execution_receipts: list[ReevuApprovalExecutionReceiptResponse]
    playbook_runs: list[ReevuPlaybookRunResponse]
    expert_lanes: list[ReevuExpertLaneStateResponse]
    connector_tools: list[ReevuConnectorToolResponse]
    trust_reviews: list[ReevuTrustPromotionReviewResponse]
    summary: JsonDict


class ReevuWorkbenchSyncResponse(BaseModel):
    case_file: ReevuCaseFileResponse
    approval_gates: list[ReevuApprovalGateResponse]


class ReevuApprovalDecisionRequest(BaseModel):
    model_config = ConfigDict(extra="ignore")

    action: Literal["reviewed", "approved", "rejected", "escalated"]
    rationale: str | None = Field(default=None, max_length=4000)
    metadata: JsonDict | None = None
