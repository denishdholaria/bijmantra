"""Tenant-scoped REEVU workbench persistence models."""

from __future__ import annotations

from datetime import datetime
from typing import TYPE_CHECKING

from sqlalchemy import Boolean, DateTime, ForeignKey, Index, Integer, String, Text, UniqueConstraint
from sqlalchemy.dialects.postgresql import JSONB
from sqlalchemy.orm import Mapped, mapped_column, relationship

from brain.shared import BaseModel


if TYPE_CHECKING:
    from app.models.core import Organization, User


class ReevuCaseFile(BaseModel):
    """Resumable agricultural decision case owned by one organization."""

    __tablename__ = "reevu_case_files"
    __table_args__ = (
        UniqueConstraint("organization_id", "external_case_id", name="uq_reevu_case_files_org_case"),
        Index("ix_reevu_case_files_org_status_updated", "organization_id", "status", "updated_at"),
        {"extend_existing": True},
    )

    organization_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("organizations.id"), nullable=False, index=True
    )
    external_case_id: Mapped[str] = mapped_column(String(255), nullable=False, index=True)
    title: Mapped[str] = mapped_column(String(255), nullable=False)
    status: Mapped[str] = mapped_column(String(32), nullable=False, default="open", index=True)
    latest_user_message: Mapped[str | None] = mapped_column(Text, nullable=True)
    message_count: Mapped[int] = mapped_column(Integer, nullable=False, default=0)
    run_count: Mapped[int] = mapped_column(Integer, nullable=False, default=0)
    evidence_snapshot_count: Mapped[int] = mapped_column(Integer, nullable=False, default=0)
    artifact_count: Mapped[int] = mapped_column(Integer, nullable=False, default=0)
    decision_count: Mapped[int] = mapped_column(Integer, nullable=False, default=0)
    run_ids: Mapped[list[str]] = mapped_column(JSONB, nullable=False, default=list)
    domains: Mapped[list[str]] = mapped_column(JSONB, nullable=False, default=list)
    summary_metadata: Mapped[dict | None] = mapped_column(JSONB, nullable=True)
    updated_by_user_id: Mapped[int | None] = mapped_column(
        Integer, ForeignKey("users.id"), nullable=True, index=True
    )
    closed_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True), nullable=True)

    organization: Mapped["Organization"] = relationship("Organization")
    updated_by_user: Mapped["User | None"] = relationship("User")
    messages: Mapped[list["ReevuCaseMessage"]] = relationship(
        "ReevuCaseMessage", back_populates="case_file", cascade="all, delete-orphan"
    )
    artifacts: Mapped[list["ReevuCaseArtifact"]] = relationship(
        "ReevuCaseArtifact", back_populates="case_file", cascade="all, delete-orphan"
    )
    evidence_snapshots: Mapped[list["ReevuCaseEvidenceSnapshot"]] = relationship(
        "ReevuCaseEvidenceSnapshot", back_populates="case_file", cascade="all, delete-orphan"
    )
    approval_gates: Mapped[list["ReevuApprovalGate"]] = relationship(
        "ReevuApprovalGate", back_populates="case_file"
    )
    run_events: Mapped[list["ReevuRunEventJournal"]] = relationship(
        "ReevuRunEventJournal", back_populates="case_file"
    )
    artifact_ingestions: Mapped[list["ReevuArtifactIngestion"]] = relationship(
        "ReevuArtifactIngestion", back_populates="case_file"
    )
    playbook_runs: Mapped[list["ReevuPlaybookRun"]] = relationship(
        "ReevuPlaybookRun", back_populates="case_file"
    )
    expert_lanes: Mapped[list["ReevuExpertLaneState"]] = relationship(
        "ReevuExpertLaneState", back_populates="case_file", cascade="all, delete-orphan"
    )


class ReevuCaseMessage(BaseModel):
    """Conversation turn materialized into a decision case."""

    __tablename__ = "reevu_case_messages"
    __table_args__ = (
        UniqueConstraint("case_file_id", "message_id", name="uq_reevu_case_messages_case_message"),
        Index("ix_reevu_case_messages_org_case_created", "organization_id", "case_file_id", "created_at"),
        {"extend_existing": True},
    )

    organization_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("organizations.id"), nullable=False, index=True
    )
    case_file_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("reevu_case_files.id", ondelete="CASCADE"), nullable=False, index=True
    )
    message_id: Mapped[str] = mapped_column(String(255), nullable=False, index=True)
    role: Mapped[str] = mapped_column(String(32), nullable=False)
    content: Mapped[str] = mapped_column(Text, nullable=False)
    occurred_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True), nullable=True)
    message_metadata: Mapped[dict | None] = mapped_column(JSONB, nullable=True)

    case_file: Mapped["ReevuCaseFile"] = relationship("ReevuCaseFile", back_populates="messages")


class ReevuCaseArtifact(BaseModel):
    """Scoped file, generated packet, draft, table, or recommendation."""

    __tablename__ = "reevu_case_artifacts"
    __table_args__ = (
        UniqueConstraint("case_file_id", "artifact_id", name="uq_reevu_case_artifacts_case_artifact"),
        Index("ix_reevu_case_artifacts_org_case_created", "organization_id", "case_file_id", "created_at"),
        {"extend_existing": True},
    )

    organization_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("organizations.id"), nullable=False, index=True
    )
    case_file_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("reevu_case_files.id", ondelete="CASCADE"), nullable=False, index=True
    )
    artifact_id: Mapped[str] = mapped_column(String(255), nullable=False, index=True)
    kind: Mapped[str] = mapped_column(String(64), nullable=False)
    title: Mapped[str] = mapped_column(String(255), nullable=False)
    trust_state: Mapped[str] = mapped_column(String(64), nullable=False)
    detail: Mapped[str] = mapped_column(Text, nullable=False)
    source: Mapped[str] = mapped_column(String(64), nullable=False)
    artifact_metadata: Mapped[dict | None] = mapped_column(JSONB, nullable=True)

    case_file: Mapped["ReevuCaseFile"] = relationship("ReevuCaseFile", back_populates="artifacts")


class ReevuCaseEvidenceSnapshot(BaseModel):
    """Point-in-time evidence envelope captured for an advisory case."""

    __tablename__ = "reevu_case_evidence_snapshots"
    __table_args__ = (
        UniqueConstraint("case_file_id", "snapshot_id", name="uq_reevu_case_evidence_case_snapshot"),
        Index("ix_reevu_case_evidence_org_case_created", "organization_id", "case_file_id", "created_at"),
        {"extend_existing": True},
    )

    organization_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("organizations.id"), nullable=False, index=True
    )
    case_file_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("reevu_case_files.id", ondelete="CASCADE"), nullable=False, index=True
    )
    snapshot_id: Mapped[str] = mapped_column(String(255), nullable=False, index=True)
    trust_state: Mapped[str] = mapped_column(String(64), nullable=False)
    evidence_envelope: Mapped[dict] = mapped_column(JSONB, nullable=False)
    retrieval_audit: Mapped[dict | None] = mapped_column(JSONB, nullable=True)
    plan_execution_summary: Mapped[dict | None] = mapped_column(JSONB, nullable=True)
    created_by_message_id: Mapped[str | None] = mapped_column(String(255), nullable=True)
    captured_by_user_id: Mapped[int | None] = mapped_column(Integer, ForeignKey("users.id"), nullable=True)

    case_file: Mapped["ReevuCaseFile"] = relationship("ReevuCaseFile", back_populates="evidence_snapshots")
    captured_by_user: Mapped["User | None"] = relationship("User")


class ReevuApprovalGate(BaseModel):
    """Durable human gate for high-impact REEVU actions."""

    __tablename__ = "reevu_approval_gates"
    __table_args__ = (
        UniqueConstraint("organization_id", "approval_id", name="uq_reevu_approval_gates_org_approval"),
        Index("ix_reevu_approval_gates_org_status_created", "organization_id", "status", "created_at"),
        Index("ix_reevu_approval_gates_org_case_status", "organization_id", "case_file_id", "status"),
        {"extend_existing": True},
    )

    organization_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("organizations.id"), nullable=False, index=True
    )
    case_file_id: Mapped[int | None] = mapped_column(
        Integer, ForeignKey("reevu_case_files.id", ondelete="SET NULL"), nullable=True, index=True
    )
    approval_id: Mapped[str] = mapped_column(String(320), nullable=False, index=True)
    run_id: Mapped[str | None] = mapped_column(String(255), nullable=True, index=True)
    event_id: Mapped[str | None] = mapped_column(String(255), nullable=True)
    kind: Mapped[str] = mapped_column(String(64), nullable=False)
    title: Mapped[str] = mapped_column(String(255), nullable=False)
    status: Mapped[str] = mapped_column(String(32), nullable=False, default="pending_review", index=True)
    reason: Mapped[str] = mapped_column(Text, nullable=False)
    trust_state: Mapped[str] = mapped_column(String(64), nullable=False)
    tool_display_name: Mapped[str | None] = mapped_column(String(255), nullable=True)
    tool_name: Mapped[str | None] = mapped_column(String(255), nullable=True)
    authority_level: Mapped[str | None] = mapped_column(String(255), nullable=True)
    records_touched: Mapped[int | None] = mapped_column(Integer, nullable=True)
    requested_by_user_id: Mapped[int | None] = mapped_column(Integer, ForeignKey("users.id"), nullable=True)
    decided_by_user_id: Mapped[int | None] = mapped_column(Integer, ForeignKey("users.id"), nullable=True)
    decided_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True), nullable=True)
    decision_rationale: Mapped[str | None] = mapped_column(Text, nullable=True)
    decision_metadata: Mapped[dict | None] = mapped_column(JSONB, nullable=True)

    organization: Mapped["Organization"] = relationship("Organization")
    case_file: Mapped["ReevuCaseFile | None"] = relationship("ReevuCaseFile", back_populates="approval_gates")
    requested_by_user: Mapped["User | None"] = relationship("User", foreign_keys=[requested_by_user_id])
    decided_by_user: Mapped["User | None"] = relationship("User", foreign_keys=[decided_by_user_id])
    decisions: Mapped[list["ReevuApprovalDecision"]] = relationship(
        "ReevuApprovalDecision", back_populates="approval_gate", cascade="all, delete-orphan"
    )
    execution_receipts: Mapped[list["ReevuApprovalExecutionReceipt"]] = relationship(
        "ReevuApprovalExecutionReceipt", back_populates="approval_gate", cascade="all, delete-orphan"
    )


class ReevuApprovalDecision(BaseModel):
    """Immutable approval decision receipt for a REEVU gate."""

    __tablename__ = "reevu_approval_decisions"
    __table_args__ = (
        Index("ix_reevu_approval_decisions_org_gate_created", "organization_id", "approval_gate_id", "created_at"),
        {"extend_existing": True},
    )

    organization_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("organizations.id"), nullable=False, index=True
    )
    approval_gate_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("reevu_approval_gates.id", ondelete="CASCADE"), nullable=False, index=True
    )
    action: Mapped[str] = mapped_column(String(32), nullable=False)
    rationale: Mapped[str | None] = mapped_column(Text, nullable=True)
    actor_user_id: Mapped[int | None] = mapped_column(Integer, ForeignKey("users.id"), nullable=True)
    decision_metadata: Mapped[dict | None] = mapped_column(JSONB, nullable=True)

    organization: Mapped["Organization"] = relationship("Organization")
    approval_gate: Mapped["ReevuApprovalGate"] = relationship("ReevuApprovalGate", back_populates="decisions")
    actor_user: Mapped["User | None"] = relationship("User")


class ReevuRunEventJournal(BaseModel):
    """First-class ReevuRun timeline event persisted outside the chat transcript."""

    __tablename__ = "reevu_run_event_journal"
    __table_args__ = (
        UniqueConstraint("organization_id", "event_id", name="uq_reevu_run_event_journal_org_event"),
        Index("ix_reevu_run_events_org_case_created", "organization_id", "case_file_id", "created_at"),
        Index("ix_reevu_run_events_org_run_sequence", "organization_id", "run_id", "sequence_index"),
        Index("ix_reevu_run_events_org_event_status", "organization_id", "event", "status"),
        {"extend_existing": True},
    )

    organization_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("organizations.id"), nullable=False, index=True
    )
    case_file_id: Mapped[int | None] = mapped_column(
        Integer, ForeignKey("reevu_case_files.id", ondelete="SET NULL"), nullable=True, index=True
    )
    run_id: Mapped[str | None] = mapped_column(String(255), nullable=True, index=True)
    event_id: Mapped[str] = mapped_column(String(255), nullable=False, index=True)
    event: Mapped[str] = mapped_column(String(96), nullable=False, index=True)
    status: Mapped[str] = mapped_column(String(64), nullable=False, index=True)
    title: Mapped[str | None] = mapped_column(String(255), nullable=True)
    detail: Mapped[str | None] = mapped_column(Text, nullable=True)
    stage: Mapped[str | None] = mapped_column(String(96), nullable=True)
    sequence_index: Mapped[int | None] = mapped_column(Integer, nullable=True)
    tool_name: Mapped[str | None] = mapped_column(String(255), nullable=True, index=True)
    tool_display_name: Mapped[str | None] = mapped_column(String(255), nullable=True)
    connector_id: Mapped[str | None] = mapped_column(String(255), nullable=True)
    authority_level: Mapped[str | None] = mapped_column(String(255), nullable=True)
    trust_state: Mapped[str | None] = mapped_column(String(64), nullable=True, index=True)
    duration_ms: Mapped[int | None] = mapped_column(Integer, nullable=True)
    records_touched: Mapped[int | None] = mapped_column(Integer, nullable=True)
    event_payload: Mapped[dict | None] = mapped_column(JSONB, nullable=True)
    emitted_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True), nullable=True)

    organization: Mapped["Organization"] = relationship("Organization")
    case_file: Mapped["ReevuCaseFile | None"] = relationship("ReevuCaseFile", back_populates="run_events")


class ReevuArtifactIngestion(BaseModel):
    """Formal ingestion profile for uploaded or generated artifacts."""

    __tablename__ = "reevu_artifact_ingestions"
    __table_args__ = (
        UniqueConstraint("organization_id", "ingestion_id", name="uq_reevu_artifact_ingestions_org_ingestion"),
        UniqueConstraint("case_file_id", "artifact_id", name="uq_reevu_artifact_ingestions_case_artifact"),
        Index("ix_reevu_artifact_ingestions_org_case_status", "organization_id", "case_file_id", "ingestion_status"),
        Index("ix_reevu_artifact_ingestions_org_trust", "organization_id", "trust_state", "authority_state"),
        {"extend_existing": True},
    )

    organization_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("organizations.id"), nullable=False, index=True
    )
    case_file_id: Mapped[int | None] = mapped_column(
        Integer, ForeignKey("reevu_case_files.id", ondelete="SET NULL"), nullable=True, index=True
    )
    artifact_id: Mapped[str] = mapped_column(String(255), nullable=False, index=True)
    ingestion_id: Mapped[str] = mapped_column(String(255), nullable=False, index=True)
    kind: Mapped[str] = mapped_column(String(64), nullable=False, index=True)
    file_name: Mapped[str | None] = mapped_column(String(512), nullable=True)
    mime_type: Mapped[str | None] = mapped_column(String(255), nullable=True)
    size_bytes: Mapped[int | None] = mapped_column(Integer, nullable=True)
    source: Mapped[str] = mapped_column(String(64), nullable=False, default="user")
    trust_state: Mapped[str] = mapped_column(String(64), nullable=False, default="user_provided", index=True)
    ingestion_status: Mapped[str] = mapped_column(String(64), nullable=False, default="pending", index=True)
    authority_state: Mapped[str] = mapped_column(String(64), nullable=False, default="task_context", index=True)
    content_hash: Mapped[str | None] = mapped_column(String(128), nullable=True)
    summary: Mapped[dict | None] = mapped_column(JSONB, nullable=True)
    artifact_metadata: Mapped[dict | None] = mapped_column(JSONB, nullable=True)
    created_by_user_id: Mapped[int | None] = mapped_column(Integer, ForeignKey("users.id"), nullable=True)

    organization: Mapped["Organization"] = relationship("Organization")
    case_file: Mapped["ReevuCaseFile | None"] = relationship("ReevuCaseFile", back_populates="artifact_ingestions")
    created_by_user: Mapped["User | None"] = relationship("User")


class ReevuPlaybookRun(BaseModel):
    """Executable REEVU domain workflow run."""

    __tablename__ = "reevu_playbook_runs"
    __table_args__ = (
        UniqueConstraint("organization_id", "playbook_run_id", name="uq_reevu_playbook_runs_org_run"),
        Index("ix_reevu_playbook_runs_org_case_status", "organization_id", "case_file_id", "status"),
        Index("ix_reevu_playbook_runs_org_playbook", "organization_id", "playbook_id", "created_at"),
        {"extend_existing": True},
    )

    organization_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("organizations.id"), nullable=False, index=True
    )
    case_file_id: Mapped[int | None] = mapped_column(
        Integer, ForeignKey("reevu_case_files.id", ondelete="SET NULL"), nullable=True, index=True
    )
    playbook_run_id: Mapped[str] = mapped_column(String(255), nullable=False, index=True)
    playbook_id: Mapped[str] = mapped_column(String(128), nullable=False, index=True)
    title: Mapped[str] = mapped_column(String(255), nullable=False)
    status: Mapped[str] = mapped_column(String(64), nullable=False, default="queued", index=True)
    trigger_hint: Mapped[str | None] = mapped_column(Text, nullable=True)
    trust_state: Mapped[str] = mapped_column(String(64), nullable=False, default="requires_review")
    lanes: Mapped[list[str]] = mapped_column(JSONB, nullable=False, default=list)
    steps: Mapped[list[dict]] = mapped_column(JSONB, nullable=False, default=list)
    started_by_user_id: Mapped[int | None] = mapped_column(Integer, ForeignKey("users.id"), nullable=True)
    completed_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True), nullable=True)

    organization: Mapped["Organization"] = relationship("Organization")
    case_file: Mapped["ReevuCaseFile | None"] = relationship("ReevuCaseFile", back_populates="playbook_runs")
    started_by_user: Mapped["User | None"] = relationship("User")


class ReevuConnectorTool(BaseModel):
    """Tenant-visible backend authority registry for REEVU tools and connectors."""

    __tablename__ = "reevu_connector_tools"
    __table_args__ = (
        UniqueConstraint("organization_id", "connector_id", name="uq_reevu_connector_tools_org_connector"),
        Index("ix_reevu_connector_tools_org_category", "organization_id", "category", "enabled"),
        Index("ix_reevu_connector_tools_org_health", "organization_id", "health_status", "enabled"),
        {"extend_existing": True},
    )

    organization_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("organizations.id"), nullable=False, index=True
    )
    connector_id: Mapped[str] = mapped_column(String(255), nullable=False, index=True)
    display_name: Mapped[str] = mapped_column(String(255), nullable=False)
    category: Mapped[str] = mapped_column(String(64), nullable=False, index=True)
    description: Mapped[str] = mapped_column(Text, nullable=False)
    authority_level: Mapped[str] = mapped_column(String(255), nullable=False)
    trust_state: Mapped[str] = mapped_column(String(64), nullable=False, index=True)
    permissions: Mapped[list[str]] = mapped_column(JSONB, nullable=False, default=list)
    audit_event: Mapped[str] = mapped_column(String(255), nullable=False)
    health_status: Mapped[str] = mapped_column(String(64), nullable=False, default="available", index=True)
    capability_id: Mapped[str] = mapped_column(String(255), nullable=False)
    owner_domain: Mapped[str] = mapped_column(String(128), nullable=False)
    lifecycle_state: Mapped[str] = mapped_column(String(64), nullable=False, default="beta")
    enabled: Mapped[bool] = mapped_column(Boolean, nullable=False, default=True, index=True)
    connector_metadata: Mapped[dict | None] = mapped_column(JSONB, nullable=True)

    organization: Mapped["Organization"] = relationship("Organization")


class ReevuExpertLaneState(BaseModel):
    """Per-case reasoning lane state for multi-expert synthesis."""

    __tablename__ = "reevu_expert_lane_states"
    __table_args__ = (
        UniqueConstraint("case_file_id", "lane_id", name="uq_reevu_expert_lane_states_case_lane"),
        Index("ix_reevu_expert_lane_states_org_case_status", "organization_id", "case_file_id", "status"),
        {"extend_existing": True},
    )

    organization_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("organizations.id"), nullable=False, index=True
    )
    case_file_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("reevu_case_files.id", ondelete="CASCADE"), nullable=False, index=True
    )
    lane_id: Mapped[str] = mapped_column(String(128), nullable=False, index=True)
    label: Mapped[str] = mapped_column(String(255), nullable=False)
    description: Mapped[str | None] = mapped_column(Text, nullable=True)
    status: Mapped[str] = mapped_column(String(64), nullable=False, default="idle", index=True)
    trust_state: Mapped[str] = mapped_column(String(64), nullable=False, default="model_synthesis", index=True)
    evidence_count: Mapped[int] = mapped_column(Integer, nullable=False, default=0)
    services: Mapped[list[str]] = mapped_column(JSONB, nullable=False, default=list)
    missing_reason: Mapped[str | None] = mapped_column(Text, nullable=True)
    lane_payload: Mapped[dict | None] = mapped_column(JSONB, nullable=True)

    organization: Mapped["Organization"] = relationship("Organization")
    case_file: Mapped["ReevuCaseFile"] = relationship("ReevuCaseFile", back_populates="expert_lanes")


class ReevuTrustPromotionReview(BaseModel):
    """Formal review gate for changing a REEVU surface trust state."""

    __tablename__ = "reevu_trust_promotion_reviews"
    __table_args__ = (
        Index("ix_reevu_trust_reviews_org_surface_status", "organization_id", "surface_id", "status"),
        Index("ix_reevu_trust_reviews_org_requested_state", "organization_id", "requested_state", "status"),
        {"extend_existing": True},
    )

    organization_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("organizations.id"), nullable=False, index=True
    )
    surface_id: Mapped[str] = mapped_column(String(255), nullable=False, index=True)
    surface_name: Mapped[str] = mapped_column(String(255), nullable=False)
    from_state: Mapped[str] = mapped_column(String(64), nullable=False)
    requested_state: Mapped[str] = mapped_column(String(64), nullable=False)
    status: Mapped[str] = mapped_column(String(64), nullable=False, default="draft", index=True)
    audit_summary: Mapped[str | None] = mapped_column(Text, nullable=True)
    evidence_requirements: Mapped[list[dict]] = mapped_column(JSONB, nullable=False, default=list)
    docs_required: Mapped[list[str]] = mapped_column(JSONB, nullable=False, default=list)
    runtime_evidence: Mapped[dict | None] = mapped_column(JSONB, nullable=True)
    requested_by_user_id: Mapped[int | None] = mapped_column(Integer, ForeignKey("users.id"), nullable=True)
    decided_by_user_id: Mapped[int | None] = mapped_column(Integer, ForeignKey("users.id"), nullable=True)
    decided_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True), nullable=True)

    organization: Mapped["Organization"] = relationship("Organization")
    requested_by_user: Mapped["User | None"] = relationship("User", foreign_keys=[requested_by_user_id])
    decided_by_user: Mapped["User | None"] = relationship("User", foreign_keys=[decided_by_user_id])


class ReevuApprovalExecutionReceipt(BaseModel):
    """Execution-control receipt for an approval-gated REEVU action."""

    __tablename__ = "reevu_approval_execution_receipts"
    __table_args__ = (
        UniqueConstraint("organization_id", "idempotency_key", name="uq_reevu_approval_execution_org_idempotency"),
        Index("ix_reevu_approval_execution_org_gate_created", "organization_id", "approval_gate_id", "created_at"),
        Index("ix_reevu_approval_execution_org_status", "organization_id", "execution_status", "created_at"),
        {"extend_existing": True},
    )

    organization_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("organizations.id"), nullable=False, index=True
    )
    approval_gate_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("reevu_approval_gates.id", ondelete="CASCADE"), nullable=False, index=True
    )
    case_file_id: Mapped[int | None] = mapped_column(
        Integer, ForeignKey("reevu_case_files.id", ondelete="SET NULL"), nullable=True, index=True
    )
    action: Mapped[str] = mapped_column(String(64), nullable=False)
    execution_status: Mapped[str] = mapped_column(String(64), nullable=False, index=True)
    idempotency_key: Mapped[str] = mapped_column(String(255), nullable=False, index=True)
    rollback_strategy: Mapped[str | None] = mapped_column(Text, nullable=True)
    execution_payload: Mapped[dict | None] = mapped_column(JSONB, nullable=True)
    receipt_metadata: Mapped[dict | None] = mapped_column(JSONB, nullable=True)
    actor_user_id: Mapped[int | None] = mapped_column(Integer, ForeignKey("users.id"), nullable=True)

    organization: Mapped["Organization"] = relationship("Organization")
    approval_gate: Mapped["ReevuApprovalGate"] = relationship(
        "ReevuApprovalGate", back_populates="execution_receipts"
    )
    actor_user: Mapped["User | None"] = relationship("User")
