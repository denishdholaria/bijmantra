"""Connector, playbook, expert-lane, and trust-review orchestration for REEVU."""

from __future__ import annotations

from typing import Any

from sqlalchemy import select

from app.models.reevu_workbench import (
    ReevuCaseFile,
    ReevuConnectorTool,
    ReevuExpertLaneState,
    ReevuPlaybookRun,
    ReevuTrustPromotionReview,
)
from app.schemas.reevu_workbench import ReevuTrustPromotionReviewRequest, ReevuWorkbenchProjectionIn
from app.services.chat.workbench_catalog import (
    BUILTIN_CONNECTOR_TOOLS,
    LANE_DESCRIPTIONS,
    PLAYBOOK_DEFINITIONS,
    TRUST_PROMOTION_DOCS,
    TRUST_PROMOTION_REQUIREMENTS,
)
from app.services.chat.workbench_utils import now_utc as _now
from app.services.chat.workbench_utils import short_hash as _short_hash


class ReevuWorkbenchOrchestrationMixin:
    """Registry, playbook, lane, and trust workflow operations."""

    async def list_connector_tools(self, *, enabled_only: bool = True) -> list[ReevuConnectorTool]:
        await self._ensure_builtin_connector_tools()
        stmt = (
            select(ReevuConnectorTool)
            .where(ReevuConnectorTool.organization_id == self.organization_id)
            .order_by(ReevuConnectorTool.category.asc(), ReevuConnectorTool.connector_id.asc())
        )
        if enabled_only:
            stmt = stmt.where(ReevuConnectorTool.enabled.is_(True))
        result = await self.db.execute(stmt)
        return list(result.scalars().all())

    async def list_playbook_definitions(self) -> list[dict[str, Any]]:
        return [dict(playbook) for playbook in PLAYBOOK_DEFINITIONS]

    async def start_playbook_run(self, external_case_id: str, playbook_id: str) -> ReevuPlaybookRun:
        case_file = await self._get_case_file(external_case_id)
        if case_file is None:
            raise ValueError("case_not_found")

        playbook = next((entry for entry in PLAYBOOK_DEFINITIONS if entry["id"] == playbook_id), None)
        if playbook is None:
            raise ValueError("playbook_not_found")

        playbook_run_id = (
            f"playbook-{_short_hash(f'{self.organization_id}:{case_file.id}:{playbook_id}:{_now().isoformat()}')}"
        )
        row = ReevuPlaybookRun(
            organization_id=self.organization_id,
            case_file_id=case_file.id,
            playbook_run_id=playbook_run_id,
            playbook_id=playbook["id"],
            title=playbook["title"],
            status="planned",
            trigger_hint=playbook["trigger_hint"],
            trust_state=playbook["trust_state"],
            lanes=list(playbook["lanes"]),
            steps=[dict(step) for step in playbook["steps"]],
            started_by_user_id=self.user_id,
        )
        self.db.add(row)

        await self._upsert_playbook_lane_states(case_file, playbook)
        await self._upsert_run_event_row(
            case_file=case_file,
            event={
                "event_id": f"{playbook_run_id}:playbook.started",
                "run_id": playbook_run_id,
                "event": "playbook.started",
                "status": "planned",
                "title": playbook["title"],
                "detail": playbook["trigger_hint"],
                "trust_state": playbook["trust_state"],
                "playbook_id": playbook["id"],
            },
            sequence_index=0,
        )
        await self.db.flush()
        return row

    async def list_expert_lanes(self, external_case_id: str) -> list[ReevuExpertLaneState]:
        case_file = await self._get_case_file(external_case_id)
        if case_file is None:
            return []
        stmt = (
            select(ReevuExpertLaneState)
            .where(
                ReevuExpertLaneState.organization_id == self.organization_id,
                ReevuExpertLaneState.case_file_id == case_file.id,
            )
            .order_by(ReevuExpertLaneState.lane_id.asc())
        )
        result = await self.db.execute(stmt)
        return list(result.scalars().all())

    async def list_trust_reviews(self, *, limit: int = 50) -> list[ReevuTrustPromotionReview]:
        stmt = (
            select(ReevuTrustPromotionReview)
            .where(ReevuTrustPromotionReview.organization_id == self.organization_id)
            .order_by(ReevuTrustPromotionReview.created_at.desc(), ReevuTrustPromotionReview.id.desc())
            .limit(limit)
        )
        result = await self.db.execute(stmt)
        return list(result.scalars().all())

    async def request_trust_promotion_review(
        self,
        request: ReevuTrustPromotionReviewRequest,
    ) -> ReevuTrustPromotionReview:
        status = "no_change_requested" if request.from_state == request.requested_state else "under_review"
        audit_summary = (
            "No trust promotion has been applied. This request records the formal review workflow only; "
            "partial REEVU surfaces remain partial until audit, tests, docs, and runtime evidence are complete."
        )
        row = ReevuTrustPromotionReview(
            organization_id=self.organization_id,
            surface_id=request.surface_id[:255],
            surface_name=request.surface_name[:255],
            from_state=request.from_state[:64],
            requested_state=request.requested_state[:64],
            status=status,
            audit_summary=audit_summary,
            evidence_requirements=[dict(item) for item in TRUST_PROMOTION_REQUIREMENTS],
            docs_required=list(TRUST_PROMOTION_DOCS),
            runtime_evidence=request.runtime_evidence,
            requested_by_user_id=self.user_id,
        )
        self.db.add(row)
        await self.db.flush()
        return row

    async def _ensure_builtin_connector_tools(self) -> None:
        for definition in BUILTIN_CONNECTOR_TOOLS:
            row = await self._get_connector_tool(definition["connector_id"])
            if row is None:
                row = ReevuConnectorTool(
                    organization_id=self.organization_id,
                    connector_id=definition["connector_id"],
                    display_name=definition["display_name"],
                    category=definition["category"],
                    description=definition["description"],
                    authority_level=definition["authority_level"],
                    trust_state=definition["trust_state"],
                    permissions=list(definition["permissions"]),
                    audit_event=definition["audit_event"],
                    health_status=definition["health_status"],
                    capability_id=definition["capability_id"],
                    owner_domain=definition["owner_domain"],
                    lifecycle_state=definition["lifecycle_state"],
                    enabled=True,
                    connector_metadata={"source": "builtin_reevu_registry"},
                )
                self.db.add(row)
            else:
                row.display_name = definition["display_name"]
                row.category = definition["category"]
                row.description = definition["description"]
                row.authority_level = definition["authority_level"]
                row.trust_state = definition["trust_state"]
                row.permissions = list(definition["permissions"])
                row.audit_event = definition["audit_event"]
                row.health_status = definition["health_status"]
                row.capability_id = definition["capability_id"]
                row.owner_domain = definition["owner_domain"]
                row.lifecycle_state = definition["lifecycle_state"]
                row.connector_metadata = {
                    **(row.connector_metadata or {}),
                    "source": "builtin_reevu_registry",
                }
        await self.db.flush()

    async def _get_connector_tool(self, connector_id: str) -> ReevuConnectorTool | None:
        stmt = select(ReevuConnectorTool).where(
            ReevuConnectorTool.organization_id == self.organization_id,
            ReevuConnectorTool.connector_id == connector_id,
        )
        result = await self.db.execute(stmt)
        return result.scalar_one_or_none()

    async def _get_expert_lane_state(
        self,
        case_file_id: int,
        lane_id: str,
    ) -> ReevuExpertLaneState | None:
        stmt = select(ReevuExpertLaneState).where(
            ReevuExpertLaneState.case_file_id == case_file_id,
            ReevuExpertLaneState.lane_id == lane_id,
        )
        result = await self.db.execute(stmt)
        return result.scalar_one_or_none()

    async def _upsert_expert_lanes(
        self,
        case_file: ReevuCaseFile,
        projection: ReevuWorkbenchProjectionIn,
    ) -> None:
        for lane in projection.domain_lanes:
            row = await self._get_expert_lane_state(case_file.id, lane.id)
            if row is None:
                row = ReevuExpertLaneState(
                    organization_id=self.organization_id,
                    case_file_id=case_file.id,
                    lane_id=lane.id[:128],
                    label=lane.label[:255],
                    status=lane.status[:64],
                    trust_state=lane.trust_state[:64],
                    evidence_count=lane.evidence_count,
                    services=list(lane.services),
                )
                self.db.add(row)
            row.label = lane.label[:255]
            row.description = LANE_DESCRIPTIONS.get(lane.id)
            row.status = lane.status[:64]
            row.trust_state = lane.trust_state[:64]
            row.evidence_count = lane.evidence_count
            row.services = list(lane.services)
            row.missing_reason = lane.missing_reason
            row.lane_payload = lane.model_dump(mode="json")

    async def _upsert_playbook_lane_states(
        self,
        case_file: ReevuCaseFile,
        playbook: dict[str, Any],
    ) -> None:
        for lane_id in playbook["lanes"]:
            row = await self._get_expert_lane_state(case_file.id, lane_id)
            if row is None:
                row = ReevuExpertLaneState(
                    organization_id=self.organization_id,
                    case_file_id=case_file.id,
                    lane_id=lane_id[:128],
                    label=str(lane_id).replace("_", " ").title()[:255],
                    status="planned",
                    trust_state="requires_review" if lane_id not in {"breeding", "phenotyping"} else "trusted",
                    evidence_count=0,
                    services=[],
                )
                self.db.add(row)
            row.status = "planned" if row.status == "idle" else row.status
            row.description = LANE_DESCRIPTIONS.get(lane_id)
            row.lane_payload = {
                "source": "playbook_run",
                "playbook_id": playbook["id"],
                "playbook_title": playbook["title"],
            }
