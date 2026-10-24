"""Persistence service for REEVU advisory case files and approval gates."""

from __future__ import annotations

from datetime import datetime
from typing import Any

from sqlalchemy import select
from sqlalchemy.ext.asyncio import AsyncSession

from app.models.reevu_workbench import (
    ReevuApprovalGate,
    ReevuCaseEvidenceSnapshot,
    ReevuCaseFile,
    ReevuCaseMessage,
    ReevuPlaybookRun,
    ReevuRunEventJournal,
)
from app.schemas.reevu_workbench import ReevuWorkbenchProjectionIn
from app.services.chat.workbench_approvals import ReevuWorkbenchApprovalMixin
from app.services.chat.workbench_artifacts import ReevuWorkbenchArtifactMixin
from app.services.chat.workbench_dossier import build_dossier_summary
from app.services.chat.workbench_orchestration import ReevuWorkbenchOrchestrationMixin
from app.services.chat.workbench_utils import (
    coerce_datetime as _coerce_datetime,
    coerce_json_dict as _coerce_json_dict,
    dedupe_strings as _dedupe_strings,
    now_utc as _now,
    short_hash as _short_hash,
    snapshot_trust_state as _snapshot_trust_state,
)


class ReevuWorkbenchService(
    ReevuWorkbenchApprovalMixin,
    ReevuWorkbenchArtifactMixin,
    ReevuWorkbenchOrchestrationMixin,
):
    """Coordinates durable REEVU workbench state for one tenant."""

    def __init__(self, db: AsyncSession, organization_id: int, user_id: int | None = None) -> None:
        self.db = db
        self.organization_id = int(organization_id)
        self.user_id = int(user_id) if user_id is not None else None

    async def list_case_files(
        self,
        *,
        limit: int = 25,
        search: str | None = None,
        status: str | None = None,
        trust_state: str | None = None,
    ) -> list[ReevuCaseFile]:
        stmt = (
            select(ReevuCaseFile)
            .where(ReevuCaseFile.organization_id == self.organization_id)
            .order_by(ReevuCaseFile.updated_at.desc(), ReevuCaseFile.id.desc())
            .limit(limit)
        )
        if search:
            query = f"%{search.strip()}%"
            stmt = stmt.where(
                ReevuCaseFile.title.ilike(query) | ReevuCaseFile.latest_user_message.ilike(query)
            )
        if status:
            stmt = stmt.where(ReevuCaseFile.status == status)
        if trust_state:
            evidence_case_ids = select(ReevuCaseEvidenceSnapshot.case_file_id).where(
                ReevuCaseEvidenceSnapshot.organization_id == self.organization_id,
                ReevuCaseEvidenceSnapshot.trust_state == trust_state,
            )
            stmt = stmt.where(ReevuCaseFile.id.in_(evidence_case_ids))
        result = await self.db.execute(stmt)
        return list(result.scalars().all())

    async def get_case_file(self, external_case_id: str) -> ReevuCaseFile | None:
        return await self._get_case_file(external_case_id)

    async def upsert_case_projection(
        self,
        projection: ReevuWorkbenchProjectionIn,
    ) -> tuple[ReevuCaseFile, list[ReevuApprovalGate]]:
        case_file = await self._ensure_case_file(projection.case_file.id, title=projection.case_file.title)
        latest_user = next((message for message in reversed(projection.messages) if message.role == "user"), None)

        run_ids = _dedupe_strings(event.get("run_id") for event in projection.run_events)
        domains = _dedupe_strings(
            lane.id for lane in projection.domain_lanes if lane.status not in {"idle", "missing"}
        )

        case_file.title = projection.case_file.title[:255]
        case_file.status = projection.case_file.status
        case_file.latest_user_message = latest_user.content if latest_user else case_file.latest_user_message
        case_file.message_count = projection.case_file.message_count or len(projection.messages)
        case_file.run_count = projection.case_file.run_count or len(run_ids)
        case_file.evidence_snapshot_count = projection.case_file.evidence_snapshot_count
        case_file.artifact_count = projection.case_file.artifact_count or len(projection.artifacts)
        case_file.decision_count = projection.case_file.decision_count or len(projection.approval_gates)
        case_file.run_ids = run_ids
        case_file.domains = domains
        case_file.summary_metadata = {
            "domain_lanes": [lane.model_dump(mode="json") for lane in projection.domain_lanes],
            "run_event_count": len(projection.run_events),
        }
        case_file.updated_by_user_id = self.user_id
        case_file.closed_at = _now() if projection.case_file.status in {"completed", "failed"} else None

        await self.db.flush()

        await self._upsert_messages(case_file, projection)
        await self._upsert_run_events(case_file, projection)
        await self._upsert_artifacts(case_file, projection)
        await self._upsert_expert_lanes(case_file, projection)
        await self._upsert_evidence_snapshot(case_file, projection)
        approval_gates = await self._upsert_projection_approval_gates(case_file, projection.approval_gates)

        return case_file, approval_gates

    async def get_case_dossier(self, external_case_id: str) -> dict[str, Any] | None:
        case_file = await self._get_case_file(external_case_id)
        if case_file is None:
            return None

        connectors = await self.list_connector_tools()
        messages = await self._list_case_messages(case_file.id)
        run_events = await self.list_run_events(external_case_id=external_case_id)
        artifacts = await self._list_case_artifacts(case_file.id)
        artifact_ingestions = await self._list_artifact_ingestions(case_file.id)
        evidence_snapshots = await self._list_evidence_snapshots(case_file.id)
        approval_gates = await self.list_approval_gates(case_external_id=external_case_id, limit=100)
        approval_gate_ids = [gate.id for gate in approval_gates]
        approval_decisions = await self._list_approval_decisions(approval_gate_ids)
        approval_execution_receipts = await self._list_approval_execution_receipts(approval_gate_ids)
        playbook_runs = await self._list_playbook_runs(case_file.id)
        expert_lanes = await self.list_expert_lanes(external_case_id)
        trust_reviews = await self.list_trust_reviews(limit=25)

        summary = build_dossier_summary(
            case_file=case_file,
            messages=messages,
            run_events=run_events,
            artifacts=artifacts,
            evidence_snapshots=evidence_snapshots,
            approval_gates=approval_gates,
            approval_decisions=approval_decisions,
        )
        return {
            "case_file": case_file,
            "messages": messages,
            "run_events": run_events,
            "artifacts": artifacts,
            "artifact_ingestions": artifact_ingestions,
            "evidence_snapshots": evidence_snapshots,
            "approval_gates": approval_gates,
            "approval_decisions": approval_decisions,
            "approval_execution_receipts": approval_execution_receipts,
            "playbook_runs": playbook_runs,
            "expert_lanes": expert_lanes,
            "connector_tools": connectors,
            "trust_reviews": trust_reviews,
            "summary": summary,
        }

    async def list_run_events(
        self,
        *,
        external_case_id: str | None = None,
        run_id: str | None = None,
        limit: int = 200,
    ) -> list[ReevuRunEventJournal]:
        stmt = select(ReevuRunEventJournal).where(
            ReevuRunEventJournal.organization_id == self.organization_id
        )
        if external_case_id:
            case_file = await self._get_case_file(external_case_id)
            if case_file is None:
                return []
            stmt = stmt.where(ReevuRunEventJournal.case_file_id == case_file.id)
        if run_id:
            stmt = stmt.where(ReevuRunEventJournal.run_id == run_id)
        stmt = stmt.order_by(
            ReevuRunEventJournal.sequence_index.asc(),
            ReevuRunEventJournal.created_at.asc(),
            ReevuRunEventJournal.id.asc(),
        ).limit(limit)
        result = await self.db.execute(stmt)
        return list(result.scalars().all())

    async def _list_case_messages(self, case_file_id: int) -> list[ReevuCaseMessage]:
        stmt = (
            select(ReevuCaseMessage)
            .where(
                ReevuCaseMessage.organization_id == self.organization_id,
                ReevuCaseMessage.case_file_id == case_file_id,
            )
            .order_by(ReevuCaseMessage.occurred_at.asc(), ReevuCaseMessage.created_at.asc(), ReevuCaseMessage.id.asc())
        )
        result = await self.db.execute(stmt)
        return list(result.scalars().all())

    async def _list_evidence_snapshots(self, case_file_id: int) -> list[ReevuCaseEvidenceSnapshot]:
        stmt = (
            select(ReevuCaseEvidenceSnapshot)
            .where(
                ReevuCaseEvidenceSnapshot.organization_id == self.organization_id,
                ReevuCaseEvidenceSnapshot.case_file_id == case_file_id,
            )
            .order_by(ReevuCaseEvidenceSnapshot.created_at.desc(), ReevuCaseEvidenceSnapshot.id.desc())
        )
        result = await self.db.execute(stmt)
        return list(result.scalars().all())

    async def _list_playbook_runs(self, case_file_id: int) -> list[ReevuPlaybookRun]:
        stmt = (
            select(ReevuPlaybookRun)
            .where(
                ReevuPlaybookRun.organization_id == self.organization_id,
                ReevuPlaybookRun.case_file_id == case_file_id,
            )
            .order_by(ReevuPlaybookRun.created_at.desc(), ReevuPlaybookRun.id.desc())
        )
        result = await self.db.execute(stmt)
        return list(result.scalars().all())

    async def _get_case_file(self, external_case_id: str) -> ReevuCaseFile | None:
        stmt = select(ReevuCaseFile).where(
            ReevuCaseFile.organization_id == self.organization_id,
            ReevuCaseFile.external_case_id == external_case_id,
        )
        result = await self.db.execute(stmt)
        return result.scalar_one_or_none()

    async def _ensure_case_file(
        self,
        external_case_id: str,
        *,
        title: str,
        status: str = "open",
    ) -> ReevuCaseFile:
        case_file = await self._get_case_file(external_case_id)
        if case_file is not None:
            return case_file

        case_file = ReevuCaseFile(
            organization_id=self.organization_id,
            external_case_id=external_case_id,
            title=title[:255],
            status=status,
            message_count=0,
            run_count=0,
            evidence_snapshot_count=0,
            artifact_count=0,
            decision_count=0,
            run_ids=[],
            domains=[],
            updated_by_user_id=self.user_id,
        )
        self.db.add(case_file)
        await self.db.flush()
        return case_file

    async def _get_message(self, case_file_id: int, message_id: str) -> ReevuCaseMessage | None:
        stmt = select(ReevuCaseMessage).where(
            ReevuCaseMessage.case_file_id == case_file_id,
            ReevuCaseMessage.message_id == message_id,
        )
        result = await self.db.execute(stmt)
        return result.scalar_one_or_none()

    async def _upsert_messages(
        self,
        case_file: ReevuCaseFile,
        projection: ReevuWorkbenchProjectionIn,
    ) -> None:
        for message in projection.messages:
            row = await self._get_message(case_file.id, message.id)
            if row is None:
                row = ReevuCaseMessage(
                    organization_id=self.organization_id,
                    case_file_id=case_file.id,
                    message_id=message.id,
                    role=message.role,
                    content=message.content,
                )
                self.db.add(row)
            row.role = message.role
            row.content = message.content
            row.occurred_at = message.timestamp
            row.message_metadata = _coerce_json_dict(message.metadata)

    async def _upsert_run_events(
        self,
        case_file: ReevuCaseFile,
        projection: ReevuWorkbenchProjectionIn,
    ) -> None:
        for index, event in enumerate(projection.run_events):
            await self._upsert_run_event_row(case_file=case_file, event=event, sequence_index=index)

    async def _upsert_run_event_row(
        self,
        *,
        case_file: ReevuCaseFile,
        event: dict[str, Any],
        sequence_index: int | None,
    ) -> ReevuRunEventJournal | None:
        event_name = event.get("event")
        status = event.get("status")
        if not isinstance(event_name, str) or not isinstance(status, str):
            return None

        explicit_event_id = event.get("event_id")
        event_id = (
            explicit_event_id
            if isinstance(explicit_event_id, str) and explicit_event_id
            else f"{case_file.external_case_id}:{sequence_index or 0}:{_short_hash(str(event))}"
        )
        stmt = select(ReevuRunEventJournal).where(
            ReevuRunEventJournal.organization_id == self.organization_id,
            ReevuRunEventJournal.event_id == event_id,
        )
        result = await self.db.execute(stmt)
        row = result.scalar_one_or_none()
        if row is None:
            row = ReevuRunEventJournal(
                organization_id=self.organization_id,
                case_file_id=case_file.id,
                event_id=event_id[:255],
                event=event_name[:96],
                status=status[:64],
            )
            self.db.add(row)

        row.case_file_id = case_file.id
        row.run_id = event.get("run_id")[:255] if isinstance(event.get("run_id"), str) else None
        row.event_id = event_id[:255]
        row.event = event_name[:96]
        row.status = status[:64]
        row.title = event.get("title")[:255] if isinstance(event.get("title"), str) else None
        row.detail = event.get("detail") if isinstance(event.get("detail"), str) else None
        row.stage = event.get("stage")[:96] if isinstance(event.get("stage"), str) else None
        row.sequence_index = sequence_index
        row.tool_name = event.get("tool_name")[:255] if isinstance(event.get("tool_name"), str) else None
        row.tool_display_name = (
            event.get("tool_display_name")[:255] if isinstance(event.get("tool_display_name"), str) else None
        )
        row.connector_id = event.get("connector_id")[:255] if isinstance(event.get("connector_id"), str) else None
        row.authority_level = (
            event.get("authority_level")[:255] if isinstance(event.get("authority_level"), str) else None
        )
        row.trust_state = event.get("trust_state")[:64] if isinstance(event.get("trust_state"), str) else None
        row.duration_ms = event.get("duration_ms") if isinstance(event.get("duration_ms"), int) else None
        row.records_touched = event.get("records_touched") if isinstance(event.get("records_touched"), int) else None
        row.event_payload = event
        row.emitted_at = _coerce_datetime(event.get("ts") or event.get("emitted_at"))
        return row

    async def _get_evidence_snapshot(
        self,
        case_file_id: int,
        snapshot_id: str,
    ) -> ReevuCaseEvidenceSnapshot | None:
        stmt = select(ReevuCaseEvidenceSnapshot).where(
            ReevuCaseEvidenceSnapshot.case_file_id == case_file_id,
            ReevuCaseEvidenceSnapshot.snapshot_id == snapshot_id,
        )
        result = await self.db.execute(stmt)
        return result.scalar_one_or_none()

    async def _upsert_evidence_snapshot(
        self,
        case_file: ReevuCaseFile,
        projection: ReevuWorkbenchProjectionIn,
    ) -> None:
        if not projection.evidence_envelope:
            return

        latest_assistant_id = next(
            (message.id for message in reversed(projection.messages) if message.role == "assistant"),
            case_file.external_case_id,
        )
        snapshot_id = f"evidence-{latest_assistant_id}"
        row = await self._get_evidence_snapshot(case_file.id, snapshot_id)
        if row is None:
            row = ReevuCaseEvidenceSnapshot(
                organization_id=self.organization_id,
                case_file_id=case_file.id,
                snapshot_id=snapshot_id,
                trust_state=_snapshot_trust_state(projection.evidence_envelope),
                evidence_envelope=projection.evidence_envelope,
            )
            self.db.add(row)
        row.trust_state = _snapshot_trust_state(projection.evidence_envelope)
        row.evidence_envelope = projection.evidence_envelope
        row.retrieval_audit = projection.retrieval_audit
        row.plan_execution_summary = projection.plan_execution_summary
        row.created_by_message_id = latest_assistant_id
        row.captured_by_user_id = self.user_id
