"""Approval gate and execution-control persistence for the REEVU workbench."""

from __future__ import annotations

from sqlalchemy import select

from app.models.reevu_workbench import (
    ReevuApprovalDecision,
    ReevuApprovalExecutionReceipt,
    ReevuApprovalGate,
    ReevuCaseFile,
)
from app.schemas.reevu_workbench import (
    ReevuApprovalDecisionRequest,
    ReevuApprovalExecutionRequest,
    ReevuWorkbenchApprovalGateIn,
)
from app.services.chat.workbench_utils import case_id_for_run as _case_id_for_run
from app.services.chat.workbench_utils import now_utc as _now


TERMINAL_APPROVAL_STATUSES = {"reviewed", "approved", "rejected", "escalated", "cancelled"}


class ReevuWorkbenchApprovalMixin:
    """Approval and execution-control operations for REEVU case files."""

    async def list_approval_gates(
        self,
        *,
        case_external_id: str | None = None,
        status: str | None = None,
        limit: int = 50,
    ) -> list[ReevuApprovalGate]:
        stmt = select(ReevuApprovalGate).where(ReevuApprovalGate.organization_id == self.organization_id)
        if status:
            stmt = stmt.where(ReevuApprovalGate.status == status)
        if case_external_id:
            case_file = await self._get_case_file(case_external_id)
            if case_file is None:
                return []
            stmt = stmt.where(ReevuApprovalGate.case_file_id == case_file.id)
        stmt = stmt.order_by(ReevuApprovalGate.created_at.desc(), ReevuApprovalGate.id.desc()).limit(limit)
        result = await self.db.execute(stmt)
        return list(result.scalars().all())

    async def ensure_approval_gate(
        self,
        *,
        approval_id: str,
        kind: str,
        title: str,
        status: str = "pending_review",
        reason: str,
        trust_state: str = "requires_review",
        run_id: str | None = None,
        event_id: str | None = None,
        external_case_id: str | None = None,
        tool_display_name: str | None = None,
        tool_name: str | None = None,
        authority_level: str | None = None,
        records_touched: int | None = None,
    ) -> ReevuApprovalGate:
        case_file = await self._ensure_case_file(
            external_case_id or _case_id_for_run(run_id),
            title="REEVU advisory case",
            status="requires_review",
        )
        gate = await self._get_approval_gate(approval_id)
        if gate is None:
            gate = ReevuApprovalGate(
                organization_id=self.organization_id,
                case_file_id=case_file.id,
                approval_id=approval_id,
                kind=kind[:64],
                title=title[:255],
                status=status[:32],
                reason=reason,
                trust_state=trust_state[:64],
                requested_by_user_id=self.user_id,
            )
            self.db.add(gate)

        gate.case_file_id = case_file.id
        gate.run_id = run_id
        gate.event_id = event_id
        gate.kind = kind[:64]
        gate.title = title[:255]
        if gate.status not in TERMINAL_APPROVAL_STATUSES:
            gate.status = status[:32]
        gate.reason = reason
        gate.trust_state = trust_state[:64]
        gate.tool_display_name = tool_display_name[:255] if tool_display_name else None
        gate.tool_name = tool_name[:255] if tool_name else None
        gate.authority_level = authority_level[:255] if authority_level else None
        gate.records_touched = records_touched
        if gate.requested_by_user_id is None:
            gate.requested_by_user_id = self.user_id

        await self.db.flush()
        return gate

    async def record_approval_decision(
        self,
        approval_id: str,
        decision: ReevuApprovalDecisionRequest,
    ) -> ReevuApprovalGate:
        gate = await self._get_approval_gate(approval_id)
        if gate is None:
            raise ValueError("approval_not_found")

        gate.status = decision.action
        gate.decided_by_user_id = self.user_id
        gate.decided_at = _now()
        gate.decision_rationale = decision.rationale
        gate.decision_metadata = decision.metadata

        self.db.add(
            ReevuApprovalDecision(
                organization_id=self.organization_id,
                approval_gate_id=gate.id,
                action=decision.action,
                rationale=decision.rationale,
                actor_user_id=self.user_id,
                decision_metadata=decision.metadata,
            )
        )
        await self.db.flush()
        return gate

    async def record_approval_execution(
        self,
        approval_id: str,
        request: ReevuApprovalExecutionRequest,
    ) -> ReevuApprovalExecutionReceipt:
        existing = await self._get_execution_receipt_by_idempotency(request.idempotency_key)
        if existing is not None:
            return existing

        gate = await self._get_approval_gate(approval_id)
        if gate is None:
            raise ValueError("approval_not_found")

        execution_status = self._execution_status_for(gate, request.action)
        metadata = {
            **(request.metadata or {}),
            "pre_execution_gate_status": gate.status,
            "approval_id": gate.approval_id,
            "blocked_reason": None
            if execution_status in {"queued", "rolled_back"}
            else "Approval gate must be explicitly approved before execution.",
            "executor_note": (
                "Execution is queued for a domain executor; this receipt does not imply data mutation."
                if execution_status == "queued"
                else "No operational mutation was performed by this control-plane endpoint."
            ),
        }
        receipt = ReevuApprovalExecutionReceipt(
            organization_id=self.organization_id,
            approval_gate_id=gate.id,
            case_file_id=gate.case_file_id,
            action=request.action,
            execution_status=execution_status,
            idempotency_key=request.idempotency_key,
            rollback_strategy=request.rollback_strategy,
            execution_payload=request.payload,
            receipt_metadata=metadata,
            actor_user_id=self.user_id,
        )
        self.db.add(receipt)
        await self.db.flush()
        return receipt

    async def _list_approval_decisions(self, approval_gate_ids: list[int]) -> list[ReevuApprovalDecision]:
        if not approval_gate_ids:
            return []
        stmt = (
            select(ReevuApprovalDecision)
            .where(
                ReevuApprovalDecision.organization_id == self.organization_id,
                ReevuApprovalDecision.approval_gate_id.in_(approval_gate_ids),
            )
            .order_by(ReevuApprovalDecision.created_at.asc(), ReevuApprovalDecision.id.asc())
        )
        result = await self.db.execute(stmt)
        return list(result.scalars().all())

    async def _list_approval_execution_receipts(
        self,
        approval_gate_ids: list[int],
    ) -> list[ReevuApprovalExecutionReceipt]:
        if not approval_gate_ids:
            return []
        stmt = (
            select(ReevuApprovalExecutionReceipt)
            .where(
                ReevuApprovalExecutionReceipt.organization_id == self.organization_id,
                ReevuApprovalExecutionReceipt.approval_gate_id.in_(approval_gate_ids),
            )
            .order_by(ReevuApprovalExecutionReceipt.created_at.asc(), ReevuApprovalExecutionReceipt.id.asc())
        )
        result = await self.db.execute(stmt)
        return list(result.scalars().all())

    async def _get_execution_receipt_by_idempotency(
        self,
        idempotency_key: str,
    ) -> ReevuApprovalExecutionReceipt | None:
        stmt = select(ReevuApprovalExecutionReceipt).where(
            ReevuApprovalExecutionReceipt.organization_id == self.organization_id,
            ReevuApprovalExecutionReceipt.idempotency_key == idempotency_key,
        )
        result = await self.db.execute(stmt)
        return result.scalar_one_or_none()

    def _execution_status_for(self, gate: ReevuApprovalGate, action: str) -> str:
        if action == "block":
            return "blocked"
        if action == "rollback":
            return "rolled_back"
        if action in {"execute", "queue"} and gate.status == "approved":
            return "queued"
        return "blocked"

    async def _get_approval_gate(self, approval_id: str) -> ReevuApprovalGate | None:
        stmt = select(ReevuApprovalGate).where(
            ReevuApprovalGate.organization_id == self.organization_id,
            ReevuApprovalGate.approval_id == approval_id,
        )
        result = await self.db.execute(stmt)
        return result.scalar_one_or_none()

    async def _upsert_projection_approval_gates(
        self,
        case_file: ReevuCaseFile,
        gates: list[ReevuWorkbenchApprovalGateIn],
    ) -> list[ReevuApprovalGate]:
        rows: list[ReevuApprovalGate] = []
        for gate in gates:
            row = await self.ensure_approval_gate(
                approval_id=gate.id,
                kind=gate.kind,
                title=gate.title,
                status=gate.status,
                reason=gate.reason,
                trust_state=gate.trust_state,
                run_id=gate.run_id,
                event_id=gate.event_id,
                external_case_id=case_file.external_case_id,
                tool_display_name=gate.tool_display_name,
                tool_name=gate.tool_name,
                authority_level=gate.authority_level,
                records_touched=gate.records_touched,
            )
            rows.append(row)
        return rows
