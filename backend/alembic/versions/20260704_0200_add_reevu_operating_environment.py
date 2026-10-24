"""Add REEVU operating-environment persistence.

Revision ID: 20260704_0200
Revises: 20260704_0100
Create Date: 2026-07-04 02:00:00.000000
"""

import sqlalchemy as sa
from sqlalchemy.dialects import postgresql

from alembic import op


revision = "20260704_0200"
down_revision = "20260704_0100"
branch_labels = None
depends_on = None


TABLES = (
    "reevu_run_event_journal",
    "reevu_artifact_ingestions",
    "reevu_playbook_runs",
    "reevu_connector_tools",
    "reevu_expert_lane_states",
    "reevu_trust_promotion_reviews",
    "reevu_approval_execution_receipts",
)


def _is_postgresql() -> bool:
    return op.get_bind().dialect.name == "postgresql"


def _json_type():
    return postgresql.JSONB(astext_type=sa.Text()) if _is_postgresql() else sa.JSON()


def _timestamps() -> tuple[sa.Column, sa.Column]:
    return (
        sa.Column("created_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
        sa.Column("updated_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
    )


def _enable_tenant_rls(table_name: str) -> None:
    if not _is_postgresql():
        return
    op.execute(
        f"""
        ALTER TABLE {table_name} ENABLE ROW LEVEL SECURITY;
        ALTER TABLE {table_name} FORCE ROW LEVEL SECURITY;
        DROP POLICY IF EXISTS {table_name}_tenant_isolation ON {table_name};
        CREATE POLICY {table_name}_tenant_isolation ON {table_name}
            FOR ALL
            USING (
                current_organization_id() = 0
                OR organization_id = current_organization_id()
            )
            WITH CHECK (
                current_organization_id() = 0
                OR organization_id = current_organization_id()
            );
        """
    )


def _disable_tenant_rls(table_name: str) -> None:
    if not _is_postgresql():
        return
    op.execute(
        f"""
        DROP POLICY IF EXISTS {table_name}_tenant_isolation ON {table_name};
        ALTER TABLE {table_name} DISABLE ROW LEVEL SECURITY;
        """
    )


def upgrade() -> None:
    json_type = _json_type()

    op.create_table(
        "reevu_run_event_journal",
        sa.Column("id", sa.BigInteger(), sa.Identity(), nullable=False),
        sa.Column("organization_id", sa.BigInteger(), nullable=False),
        sa.Column("case_file_id", sa.BigInteger(), nullable=True),
        sa.Column("run_id", sa.String(length=255), nullable=True),
        sa.Column("event_id", sa.String(length=255), nullable=False),
        sa.Column("event", sa.String(length=96), nullable=False),
        sa.Column("status", sa.String(length=64), nullable=False),
        sa.Column("title", sa.String(length=255), nullable=True),
        sa.Column("detail", sa.Text(), nullable=True),
        sa.Column("stage", sa.String(length=96), nullable=True),
        sa.Column("sequence_index", sa.Integer(), nullable=True),
        sa.Column("tool_name", sa.String(length=255), nullable=True),
        sa.Column("tool_display_name", sa.String(length=255), nullable=True),
        sa.Column("connector_id", sa.String(length=255), nullable=True),
        sa.Column("authority_level", sa.String(length=255), nullable=True),
        sa.Column("trust_state", sa.String(length=64), nullable=True),
        sa.Column("duration_ms", sa.Integer(), nullable=True),
        sa.Column("records_touched", sa.Integer(), nullable=True),
        sa.Column("event_payload", json_type, nullable=True),
        sa.Column("emitted_at", sa.DateTime(timezone=True), nullable=True),
        *_timestamps(),
        sa.ForeignKeyConstraint(["organization_id"], ["organizations.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["case_file_id"], ["reevu_case_files.id"], ondelete="SET NULL"),
        sa.PrimaryKeyConstraint("id"),
        sa.UniqueConstraint("organization_id", "event_id", name="uq_reevu_run_event_journal_org_event"),
    )
    op.create_index("ix_reevu_run_event_journal_organization_id", "reevu_run_event_journal", ["organization_id"])
    op.create_index("ix_reevu_run_event_journal_case_file_id", "reevu_run_event_journal", ["case_file_id"])
    op.create_index("ix_reevu_run_event_journal_run_id", "reevu_run_event_journal", ["run_id"])
    op.create_index("ix_reevu_run_event_journal_event_id", "reevu_run_event_journal", ["event_id"])
    op.create_index("ix_reevu_run_event_journal_event", "reevu_run_event_journal", ["event"])
    op.create_index("ix_reevu_run_event_journal_status", "reevu_run_event_journal", ["status"])
    op.create_index("ix_reevu_run_event_journal_tool_name", "reevu_run_event_journal", ["tool_name"])
    op.create_index("ix_reevu_run_event_journal_trust_state", "reevu_run_event_journal", ["trust_state"])
    op.create_index(
        "ix_reevu_run_events_org_case_created",
        "reevu_run_event_journal",
        ["organization_id", "case_file_id", "created_at"],
    )
    op.create_index(
        "ix_reevu_run_events_org_run_sequence",
        "reevu_run_event_journal",
        ["organization_id", "run_id", "sequence_index"],
    )
    op.create_index(
        "ix_reevu_run_events_org_event_status",
        "reevu_run_event_journal",
        ["organization_id", "event", "status"],
    )

    op.create_table(
        "reevu_artifact_ingestions",
        sa.Column("id", sa.BigInteger(), sa.Identity(), nullable=False),
        sa.Column("organization_id", sa.BigInteger(), nullable=False),
        sa.Column("case_file_id", sa.BigInteger(), nullable=True),
        sa.Column("artifact_id", sa.String(length=255), nullable=False),
        sa.Column("ingestion_id", sa.String(length=255), nullable=False),
        sa.Column("kind", sa.String(length=64), nullable=False),
        sa.Column("file_name", sa.String(length=512), nullable=True),
        sa.Column("mime_type", sa.String(length=255), nullable=True),
        sa.Column("size_bytes", sa.Integer(), nullable=True),
        sa.Column("source", sa.String(length=64), nullable=False),
        sa.Column("trust_state", sa.String(length=64), nullable=False),
        sa.Column("ingestion_status", sa.String(length=64), nullable=False),
        sa.Column("authority_state", sa.String(length=64), nullable=False),
        sa.Column("content_hash", sa.String(length=128), nullable=True),
        sa.Column("summary", json_type, nullable=True),
        sa.Column("artifact_metadata", json_type, nullable=True),
        sa.Column("created_by_user_id", sa.BigInteger(), nullable=True),
        *_timestamps(),
        sa.ForeignKeyConstraint(["organization_id"], ["organizations.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["case_file_id"], ["reevu_case_files.id"], ondelete="SET NULL"),
        sa.ForeignKeyConstraint(["created_by_user_id"], ["users.id"], ondelete="SET NULL"),
        sa.PrimaryKeyConstraint("id"),
        sa.UniqueConstraint("organization_id", "ingestion_id", name="uq_reevu_artifact_ingestions_org_ingestion"),
        sa.UniqueConstraint("case_file_id", "artifact_id", name="uq_reevu_artifact_ingestions_case_artifact"),
    )
    op.create_index("ix_reevu_artifact_ingestions_organization_id", "reevu_artifact_ingestions", ["organization_id"])
    op.create_index("ix_reevu_artifact_ingestions_case_file_id", "reevu_artifact_ingestions", ["case_file_id"])
    op.create_index("ix_reevu_artifact_ingestions_artifact_id", "reevu_artifact_ingestions", ["artifact_id"])
    op.create_index("ix_reevu_artifact_ingestions_ingestion_id", "reevu_artifact_ingestions", ["ingestion_id"])
    op.create_index("ix_reevu_artifact_ingestions_kind", "reevu_artifact_ingestions", ["kind"])
    op.create_index("ix_reevu_artifact_ingestions_trust_state", "reevu_artifact_ingestions", ["trust_state"])
    op.create_index("ix_reevu_artifact_ingestions_ingestion_status", "reevu_artifact_ingestions", ["ingestion_status"])
    op.create_index("ix_reevu_artifact_ingestions_authority_state", "reevu_artifact_ingestions", ["authority_state"])
    op.create_index(
        "ix_reevu_artifact_ingestions_org_case_status",
        "reevu_artifact_ingestions",
        ["organization_id", "case_file_id", "ingestion_status"],
    )
    op.create_index(
        "ix_reevu_artifact_ingestions_org_trust",
        "reevu_artifact_ingestions",
        ["organization_id", "trust_state", "authority_state"],
    )

    op.create_table(
        "reevu_playbook_runs",
        sa.Column("id", sa.BigInteger(), sa.Identity(), nullable=False),
        sa.Column("organization_id", sa.BigInteger(), nullable=False),
        sa.Column("case_file_id", sa.BigInteger(), nullable=True),
        sa.Column("playbook_run_id", sa.String(length=255), nullable=False),
        sa.Column("playbook_id", sa.String(length=128), nullable=False),
        sa.Column("title", sa.String(length=255), nullable=False),
        sa.Column("status", sa.String(length=64), nullable=False),
        sa.Column("trigger_hint", sa.Text(), nullable=True),
        sa.Column("trust_state", sa.String(length=64), nullable=False),
        sa.Column("lanes", json_type, nullable=False),
        sa.Column("steps", json_type, nullable=False),
        sa.Column("started_by_user_id", sa.BigInteger(), nullable=True),
        sa.Column("completed_at", sa.DateTime(timezone=True), nullable=True),
        *_timestamps(),
        sa.ForeignKeyConstraint(["organization_id"], ["organizations.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["case_file_id"], ["reevu_case_files.id"], ondelete="SET NULL"),
        sa.ForeignKeyConstraint(["started_by_user_id"], ["users.id"], ondelete="SET NULL"),
        sa.PrimaryKeyConstraint("id"),
        sa.UniqueConstraint("organization_id", "playbook_run_id", name="uq_reevu_playbook_runs_org_run"),
    )
    op.create_index("ix_reevu_playbook_runs_organization_id", "reevu_playbook_runs", ["organization_id"])
    op.create_index("ix_reevu_playbook_runs_case_file_id", "reevu_playbook_runs", ["case_file_id"])
    op.create_index("ix_reevu_playbook_runs_playbook_run_id", "reevu_playbook_runs", ["playbook_run_id"])
    op.create_index("ix_reevu_playbook_runs_playbook_id", "reevu_playbook_runs", ["playbook_id"])
    op.create_index("ix_reevu_playbook_runs_status", "reevu_playbook_runs", ["status"])
    op.create_index(
        "ix_reevu_playbook_runs_org_case_status",
        "reevu_playbook_runs",
        ["organization_id", "case_file_id", "status"],
    )
    op.create_index(
        "ix_reevu_playbook_runs_org_playbook",
        "reevu_playbook_runs",
        ["organization_id", "playbook_id", "created_at"],
    )

    op.create_table(
        "reevu_connector_tools",
        sa.Column("id", sa.BigInteger(), sa.Identity(), nullable=False),
        sa.Column("organization_id", sa.BigInteger(), nullable=False),
        sa.Column("connector_id", sa.String(length=255), nullable=False),
        sa.Column("display_name", sa.String(length=255), nullable=False),
        sa.Column("category", sa.String(length=64), nullable=False),
        sa.Column("description", sa.Text(), nullable=False),
        sa.Column("authority_level", sa.String(length=255), nullable=False),
        sa.Column("trust_state", sa.String(length=64), nullable=False),
        sa.Column("permissions", json_type, nullable=False),
        sa.Column("audit_event", sa.String(length=255), nullable=False),
        sa.Column("health_status", sa.String(length=64), nullable=False),
        sa.Column("capability_id", sa.String(length=255), nullable=False),
        sa.Column("owner_domain", sa.String(length=128), nullable=False),
        sa.Column("lifecycle_state", sa.String(length=64), nullable=False),
        sa.Column("enabled", sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column("connector_metadata", json_type, nullable=True),
        *_timestamps(),
        sa.ForeignKeyConstraint(["organization_id"], ["organizations.id"], ondelete="CASCADE"),
        sa.PrimaryKeyConstraint("id"),
        sa.UniqueConstraint("organization_id", "connector_id", name="uq_reevu_connector_tools_org_connector"),
    )
    op.create_index("ix_reevu_connector_tools_organization_id", "reevu_connector_tools", ["organization_id"])
    op.create_index("ix_reevu_connector_tools_connector_id", "reevu_connector_tools", ["connector_id"])
    op.create_index("ix_reevu_connector_tools_category", "reevu_connector_tools", ["category"])
    op.create_index("ix_reevu_connector_tools_trust_state", "reevu_connector_tools", ["trust_state"])
    op.create_index("ix_reevu_connector_tools_health_status", "reevu_connector_tools", ["health_status"])
    op.create_index("ix_reevu_connector_tools_enabled", "reevu_connector_tools", ["enabled"])
    op.create_index(
        "ix_reevu_connector_tools_org_category",
        "reevu_connector_tools",
        ["organization_id", "category", "enabled"],
    )
    op.create_index(
        "ix_reevu_connector_tools_org_health",
        "reevu_connector_tools",
        ["organization_id", "health_status", "enabled"],
    )

    op.create_table(
        "reevu_expert_lane_states",
        sa.Column("id", sa.BigInteger(), sa.Identity(), nullable=False),
        sa.Column("organization_id", sa.BigInteger(), nullable=False),
        sa.Column("case_file_id", sa.BigInteger(), nullable=False),
        sa.Column("lane_id", sa.String(length=128), nullable=False),
        sa.Column("label", sa.String(length=255), nullable=False),
        sa.Column("description", sa.Text(), nullable=True),
        sa.Column("status", sa.String(length=64), nullable=False),
        sa.Column("trust_state", sa.String(length=64), nullable=False),
        sa.Column("evidence_count", sa.Integer(), nullable=False),
        sa.Column("services", json_type, nullable=False),
        sa.Column("missing_reason", sa.Text(), nullable=True),
        sa.Column("lane_payload", json_type, nullable=True),
        *_timestamps(),
        sa.ForeignKeyConstraint(["organization_id"], ["organizations.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["case_file_id"], ["reevu_case_files.id"], ondelete="CASCADE"),
        sa.PrimaryKeyConstraint("id"),
        sa.UniqueConstraint("case_file_id", "lane_id", name="uq_reevu_expert_lane_states_case_lane"),
    )
    op.create_index("ix_reevu_expert_lane_states_organization_id", "reevu_expert_lane_states", ["organization_id"])
    op.create_index("ix_reevu_expert_lane_states_case_file_id", "reevu_expert_lane_states", ["case_file_id"])
    op.create_index("ix_reevu_expert_lane_states_lane_id", "reevu_expert_lane_states", ["lane_id"])
    op.create_index("ix_reevu_expert_lane_states_status", "reevu_expert_lane_states", ["status"])
    op.create_index("ix_reevu_expert_lane_states_trust_state", "reevu_expert_lane_states", ["trust_state"])
    op.create_index(
        "ix_reevu_expert_lane_states_org_case_status",
        "reevu_expert_lane_states",
        ["organization_id", "case_file_id", "status"],
    )

    op.create_table(
        "reevu_trust_promotion_reviews",
        sa.Column("id", sa.BigInteger(), sa.Identity(), nullable=False),
        sa.Column("organization_id", sa.BigInteger(), nullable=False),
        sa.Column("surface_id", sa.String(length=255), nullable=False),
        sa.Column("surface_name", sa.String(length=255), nullable=False),
        sa.Column("from_state", sa.String(length=64), nullable=False),
        sa.Column("requested_state", sa.String(length=64), nullable=False),
        sa.Column("status", sa.String(length=64), nullable=False),
        sa.Column("audit_summary", sa.Text(), nullable=True),
        sa.Column("evidence_requirements", json_type, nullable=False),
        sa.Column("docs_required", json_type, nullable=False),
        sa.Column("runtime_evidence", json_type, nullable=True),
        sa.Column("requested_by_user_id", sa.BigInteger(), nullable=True),
        sa.Column("decided_by_user_id", sa.BigInteger(), nullable=True),
        sa.Column("decided_at", sa.DateTime(timezone=True), nullable=True),
        *_timestamps(),
        sa.ForeignKeyConstraint(["organization_id"], ["organizations.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["requested_by_user_id"], ["users.id"], ondelete="SET NULL"),
        sa.ForeignKeyConstraint(["decided_by_user_id"], ["users.id"], ondelete="SET NULL"),
        sa.PrimaryKeyConstraint("id"),
    )
    op.create_index("ix_reevu_trust_promotion_reviews_organization_id", "reevu_trust_promotion_reviews", ["organization_id"])
    op.create_index("ix_reevu_trust_promotion_reviews_surface_id", "reevu_trust_promotion_reviews", ["surface_id"])
    op.create_index("ix_reevu_trust_promotion_reviews_status", "reevu_trust_promotion_reviews", ["status"])
    op.create_index(
        "ix_reevu_trust_reviews_org_surface_status",
        "reevu_trust_promotion_reviews",
        ["organization_id", "surface_id", "status"],
    )
    op.create_index(
        "ix_reevu_trust_reviews_org_requested_state",
        "reevu_trust_promotion_reviews",
        ["organization_id", "requested_state", "status"],
    )

    op.create_table(
        "reevu_approval_execution_receipts",
        sa.Column("id", sa.BigInteger(), sa.Identity(), nullable=False),
        sa.Column("organization_id", sa.BigInteger(), nullable=False),
        sa.Column("approval_gate_id", sa.BigInteger(), nullable=False),
        sa.Column("case_file_id", sa.BigInteger(), nullable=True),
        sa.Column("action", sa.String(length=64), nullable=False),
        sa.Column("execution_status", sa.String(length=64), nullable=False),
        sa.Column("idempotency_key", sa.String(length=255), nullable=False),
        sa.Column("rollback_strategy", sa.Text(), nullable=True),
        sa.Column("execution_payload", json_type, nullable=True),
        sa.Column("receipt_metadata", json_type, nullable=True),
        sa.Column("actor_user_id", sa.BigInteger(), nullable=True),
        *_timestamps(),
        sa.ForeignKeyConstraint(["organization_id"], ["organizations.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["approval_gate_id"], ["reevu_approval_gates.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["case_file_id"], ["reevu_case_files.id"], ondelete="SET NULL"),
        sa.ForeignKeyConstraint(["actor_user_id"], ["users.id"], ondelete="SET NULL"),
        sa.PrimaryKeyConstraint("id"),
        sa.UniqueConstraint("organization_id", "idempotency_key", name="uq_reevu_approval_execution_org_idempotency"),
    )
    op.create_index("ix_reevu_approval_execution_receipts_organization_id", "reevu_approval_execution_receipts", ["organization_id"])
    op.create_index("ix_reevu_approval_execution_receipts_approval_gate_id", "reevu_approval_execution_receipts", ["approval_gate_id"])
    op.create_index("ix_reevu_approval_execution_receipts_case_file_id", "reevu_approval_execution_receipts", ["case_file_id"])
    op.create_index("ix_reevu_approval_execution_receipts_execution_status", "reevu_approval_execution_receipts", ["execution_status"])
    op.create_index("ix_reevu_approval_execution_receipts_idempotency_key", "reevu_approval_execution_receipts", ["idempotency_key"])
    op.create_index(
        "ix_reevu_approval_execution_org_gate_created",
        "reevu_approval_execution_receipts",
        ["organization_id", "approval_gate_id", "created_at"],
    )
    op.create_index(
        "ix_reevu_approval_execution_org_status",
        "reevu_approval_execution_receipts",
        ["organization_id", "execution_status", "created_at"],
    )

    for table_name in TABLES:
        _enable_tenant_rls(table_name)


def downgrade() -> None:
    for table_name in reversed(TABLES):
        _disable_tenant_rls(table_name)

    op.drop_table("reevu_approval_execution_receipts")
    op.drop_table("reevu_trust_promotion_reviews")
    op.drop_table("reevu_expert_lane_states")
    op.drop_table("reevu_connector_tools")
    op.drop_table("reevu_playbook_runs")
    op.drop_table("reevu_artifact_ingestions")
    op.drop_table("reevu_run_event_journal")
