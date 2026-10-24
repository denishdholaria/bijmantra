"""Add REEVU workbench case files and approval gates.

Revision ID: 20260704_0100
Revises: 20260630_0100
Create Date: 2026-07-04 01:00:00.000000
"""

import sqlalchemy as sa
from sqlalchemy.dialects import postgresql

from alembic import op


revision = "20260704_0100"
down_revision = "20260630_0100"
branch_labels = None
depends_on = None


TABLES = (
    "reevu_case_files",
    "reevu_case_messages",
    "reevu_case_artifacts",
    "reevu_case_evidence_snapshots",
    "reevu_approval_gates",
    "reevu_approval_decisions",
)


def _is_postgresql() -> bool:
    return op.get_bind().dialect.name == "postgresql"


def _json_type():
    return postgresql.JSONB(astext_type=sa.Text()) if _is_postgresql() else sa.JSON()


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


def _timestamps() -> tuple[sa.Column, sa.Column]:
    return (
        sa.Column("created_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
        sa.Column("updated_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
    )


def upgrade() -> None:
    json_type = _json_type()

    op.create_table(
        "reevu_case_files",
        sa.Column("id", sa.BigInteger(), sa.Identity(), nullable=False),
        sa.Column("organization_id", sa.BigInteger(), nullable=False),
        sa.Column("external_case_id", sa.String(length=255), nullable=False),
        sa.Column("title", sa.String(length=255), nullable=False),
        sa.Column("status", sa.String(length=32), nullable=False),
        sa.Column("latest_user_message", sa.Text(), nullable=True),
        sa.Column("message_count", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("run_count", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("evidence_snapshot_count", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("artifact_count", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("decision_count", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("run_ids", json_type, nullable=False),
        sa.Column("domains", json_type, nullable=False),
        sa.Column("summary_metadata", json_type, nullable=True),
        sa.Column("updated_by_user_id", sa.BigInteger(), nullable=True),
        sa.Column("closed_at", sa.DateTime(timezone=True), nullable=True),
        *_timestamps(),
        sa.ForeignKeyConstraint(["organization_id"], ["organizations.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["updated_by_user_id"], ["users.id"], ondelete="SET NULL"),
        sa.PrimaryKeyConstraint("id"),
        sa.UniqueConstraint("organization_id", "external_case_id", name="uq_reevu_case_files_org_case"),
    )
    op.create_index("ix_reevu_case_files_external_case_id", "reevu_case_files", ["external_case_id"])
    op.create_index("ix_reevu_case_files_organization_id", "reevu_case_files", ["organization_id"])
    op.create_index("ix_reevu_case_files_status", "reevu_case_files", ["status"])
    op.create_index("ix_reevu_case_files_updated_by_user_id", "reevu_case_files", ["updated_by_user_id"])
    op.create_index(
        "ix_reevu_case_files_org_status_updated",
        "reevu_case_files",
        ["organization_id", "status", "updated_at"],
    )

    op.create_table(
        "reevu_case_messages",
        sa.Column("id", sa.BigInteger(), sa.Identity(), nullable=False),
        sa.Column("organization_id", sa.BigInteger(), nullable=False),
        sa.Column("case_file_id", sa.BigInteger(), nullable=False),
        sa.Column("message_id", sa.String(length=255), nullable=False),
        sa.Column("role", sa.String(length=32), nullable=False),
        sa.Column("content", sa.Text(), nullable=False),
        sa.Column("occurred_at", sa.DateTime(timezone=True), nullable=True),
        sa.Column("message_metadata", json_type, nullable=True),
        *_timestamps(),
        sa.ForeignKeyConstraint(["organization_id"], ["organizations.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["case_file_id"], ["reevu_case_files.id"], ondelete="CASCADE"),
        sa.PrimaryKeyConstraint("id"),
        sa.UniqueConstraint("case_file_id", "message_id", name="uq_reevu_case_messages_case_message"),
    )
    op.create_index("ix_reevu_case_messages_organization_id", "reevu_case_messages", ["organization_id"])
    op.create_index("ix_reevu_case_messages_case_file_id", "reevu_case_messages", ["case_file_id"])
    op.create_index("ix_reevu_case_messages_message_id", "reevu_case_messages", ["message_id"])
    op.create_index(
        "ix_reevu_case_messages_org_case_created",
        "reevu_case_messages",
        ["organization_id", "case_file_id", "created_at"],
    )

    op.create_table(
        "reevu_case_artifacts",
        sa.Column("id", sa.BigInteger(), sa.Identity(), nullable=False),
        sa.Column("organization_id", sa.BigInteger(), nullable=False),
        sa.Column("case_file_id", sa.BigInteger(), nullable=False),
        sa.Column("artifact_id", sa.String(length=255), nullable=False),
        sa.Column("kind", sa.String(length=64), nullable=False),
        sa.Column("title", sa.String(length=255), nullable=False),
        sa.Column("trust_state", sa.String(length=64), nullable=False),
        sa.Column("detail", sa.Text(), nullable=False),
        sa.Column("source", sa.String(length=64), nullable=False),
        sa.Column("artifact_metadata", json_type, nullable=True),
        *_timestamps(),
        sa.ForeignKeyConstraint(["organization_id"], ["organizations.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["case_file_id"], ["reevu_case_files.id"], ondelete="CASCADE"),
        sa.PrimaryKeyConstraint("id"),
        sa.UniqueConstraint("case_file_id", "artifact_id", name="uq_reevu_case_artifacts_case_artifact"),
    )
    op.create_index("ix_reevu_case_artifacts_organization_id", "reevu_case_artifacts", ["organization_id"])
    op.create_index("ix_reevu_case_artifacts_case_file_id", "reevu_case_artifacts", ["case_file_id"])
    op.create_index("ix_reevu_case_artifacts_artifact_id", "reevu_case_artifacts", ["artifact_id"])
    op.create_index(
        "ix_reevu_case_artifacts_org_case_created",
        "reevu_case_artifacts",
        ["organization_id", "case_file_id", "created_at"],
    )

    op.create_table(
        "reevu_case_evidence_snapshots",
        sa.Column("id", sa.BigInteger(), sa.Identity(), nullable=False),
        sa.Column("organization_id", sa.BigInteger(), nullable=False),
        sa.Column("case_file_id", sa.BigInteger(), nullable=False),
        sa.Column("snapshot_id", sa.String(length=255), nullable=False),
        sa.Column("trust_state", sa.String(length=64), nullable=False),
        sa.Column("evidence_envelope", json_type, nullable=False),
        sa.Column("retrieval_audit", json_type, nullable=True),
        sa.Column("plan_execution_summary", json_type, nullable=True),
        sa.Column("created_by_message_id", sa.String(length=255), nullable=True),
        sa.Column("captured_by_user_id", sa.BigInteger(), nullable=True),
        *_timestamps(),
        sa.ForeignKeyConstraint(["organization_id"], ["organizations.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["case_file_id"], ["reevu_case_files.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["captured_by_user_id"], ["users.id"], ondelete="SET NULL"),
        sa.PrimaryKeyConstraint("id"),
        sa.UniqueConstraint("case_file_id", "snapshot_id", name="uq_reevu_case_evidence_case_snapshot"),
    )
    op.create_index(
        "ix_reevu_case_evidence_snapshots_organization_id",
        "reevu_case_evidence_snapshots",
        ["organization_id"],
    )
    op.create_index("ix_reevu_case_evidence_snapshots_case_file_id", "reevu_case_evidence_snapshots", ["case_file_id"])
    op.create_index("ix_reevu_case_evidence_snapshots_snapshot_id", "reevu_case_evidence_snapshots", ["snapshot_id"])
    op.create_index(
        "ix_reevu_case_evidence_snapshots_org_case_created",
        "reevu_case_evidence_snapshots",
        ["organization_id", "case_file_id", "created_at"],
    )

    op.create_table(
        "reevu_approval_gates",
        sa.Column("id", sa.BigInteger(), sa.Identity(), nullable=False),
        sa.Column("organization_id", sa.BigInteger(), nullable=False),
        sa.Column("case_file_id", sa.BigInteger(), nullable=True),
        sa.Column("approval_id", sa.String(length=320), nullable=False),
        sa.Column("run_id", sa.String(length=255), nullable=True),
        sa.Column("event_id", sa.String(length=255), nullable=True),
        sa.Column("kind", sa.String(length=64), nullable=False),
        sa.Column("title", sa.String(length=255), nullable=False),
        sa.Column("status", sa.String(length=32), nullable=False),
        sa.Column("reason", sa.Text(), nullable=False),
        sa.Column("trust_state", sa.String(length=64), nullable=False),
        sa.Column("tool_display_name", sa.String(length=255), nullable=True),
        sa.Column("tool_name", sa.String(length=255), nullable=True),
        sa.Column("authority_level", sa.String(length=255), nullable=True),
        sa.Column("records_touched", sa.Integer(), nullable=True),
        sa.Column("requested_by_user_id", sa.BigInteger(), nullable=True),
        sa.Column("decided_by_user_id", sa.BigInteger(), nullable=True),
        sa.Column("decided_at", sa.DateTime(timezone=True), nullable=True),
        sa.Column("decision_rationale", sa.Text(), nullable=True),
        sa.Column("decision_metadata", json_type, nullable=True),
        *_timestamps(),
        sa.ForeignKeyConstraint(["organization_id"], ["organizations.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["case_file_id"], ["reevu_case_files.id"], ondelete="SET NULL"),
        sa.ForeignKeyConstraint(["requested_by_user_id"], ["users.id"], ondelete="SET NULL"),
        sa.ForeignKeyConstraint(["decided_by_user_id"], ["users.id"], ondelete="SET NULL"),
        sa.PrimaryKeyConstraint("id"),
        sa.UniqueConstraint("organization_id", "approval_id", name="uq_reevu_approval_gates_org_approval"),
    )
    op.create_index("ix_reevu_approval_gates_organization_id", "reevu_approval_gates", ["organization_id"])
    op.create_index("ix_reevu_approval_gates_case_file_id", "reevu_approval_gates", ["case_file_id"])
    op.create_index("ix_reevu_approval_gates_approval_id", "reevu_approval_gates", ["approval_id"])
    op.create_index("ix_reevu_approval_gates_run_id", "reevu_approval_gates", ["run_id"])
    op.create_index("ix_reevu_approval_gates_status", "reevu_approval_gates", ["status"])
    op.create_index("ix_reevu_approval_gates_org_status_created", "reevu_approval_gates", ["organization_id", "status", "created_at"])
    op.create_index("ix_reevu_approval_gates_org_case_status", "reevu_approval_gates", ["organization_id", "case_file_id", "status"])

    op.create_table(
        "reevu_approval_decisions",
        sa.Column("id", sa.BigInteger(), sa.Identity(), nullable=False),
        sa.Column("organization_id", sa.BigInteger(), nullable=False),
        sa.Column("approval_gate_id", sa.BigInteger(), nullable=False),
        sa.Column("action", sa.String(length=32), nullable=False),
        sa.Column("rationale", sa.Text(), nullable=True),
        sa.Column("actor_user_id", sa.BigInteger(), nullable=True),
        sa.Column("decision_metadata", json_type, nullable=True),
        *_timestamps(),
        sa.ForeignKeyConstraint(["organization_id"], ["organizations.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["approval_gate_id"], ["reevu_approval_gates.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["actor_user_id"], ["users.id"], ondelete="SET NULL"),
        sa.PrimaryKeyConstraint("id"),
    )
    op.create_index("ix_reevu_approval_decisions_organization_id", "reevu_approval_decisions", ["organization_id"])
    op.create_index("ix_reevu_approval_decisions_approval_gate_id", "reevu_approval_decisions", ["approval_gate_id"])
    op.create_index(
        "ix_reevu_approval_decisions_org_gate_created",
        "reevu_approval_decisions",
        ["organization_id", "approval_gate_id", "created_at"],
    )

    for table_name in TABLES:
        _enable_tenant_rls(table_name)


def downgrade() -> None:
    for table_name in reversed(TABLES):
        _disable_tenant_rls(table_name)

    op.drop_table("reevu_approval_decisions")
    op.drop_table("reevu_approval_gates")
    op.drop_table("reevu_case_evidence_snapshots")
    op.drop_table("reevu_case_artifacts")
    op.drop_table("reevu_case_messages")
    op.drop_table("reevu_case_files")
