from __future__ import annotations

from datetime import UTC, datetime

import pytest
from sqlalchemy import select

from app.models.reevu_workbench import (
    ReevuApprovalDecision,
    ReevuApprovalExecutionReceipt,
    ReevuApprovalGate,
    ReevuArtifactIngestion,
    ReevuConnectorTool,
    ReevuExpertLaneState,
    ReevuPlaybookRun,
    ReevuRunEventJournal,
    ReevuTrustPromotionReview,
)
from app.schemas.reevu_workbench import (
    ReevuApprovalDecisionRequest,
    ReevuApprovalExecutionRequest,
    ReevuArtifactIngestionRequest,
    ReevuTrustPromotionReviewRequest,
    ReevuWorkbenchProjectionIn,
)
from app.services.chat.workbench_service import ReevuWorkbenchService


@pytest.mark.asyncio
async def test_workbench_projection_persists_case_and_approval_decision(async_db_session, test_user):
    service = ReevuWorkbenchService(
        async_db_session,
        organization_id=int(test_user.organization_id),
        user_id=int(test_user.id),
    )
    projection = ReevuWorkbenchProjectionIn(
        case_file={
            "id": "reevu-case-run-1",
            "title": "Compare yield candidates",
            "status": "requires_review",
            "message_count": 2,
            "run_count": 1,
            "evidence_snapshot_count": 1,
            "artifact_count": 1,
            "decision_count": 1,
        },
        messages=[
            {
                "id": "user-1",
                "role": "user",
                "content": "Compare two varieties before release.",
                "timestamp": datetime(2026, 7, 4, tzinfo=UTC),
            },
            {
                "id": "assistant-1",
                "role": "assistant",
                "content": "Recommendation needs approval before operational use.",
                "timestamp": datetime(2026, 7, 4, tzinfo=UTC),
                "metadata": {"run_events": [{"run_id": "run-1"}]},
            },
        ],
        run_events=[
            {
                "run_id": "run-1",
                "event_id": "evt-run-1-approval",
                "event": "approval.requested",
                "status": "required",
                "title": "Human approval gate",
                "tool_name": "calculate_breeding_value",
                "tool_display_name": "gblup.compute",
                "trust_state": "requires_review",
                "records_touched": 12,
            },
        ],
        artifacts=[
            {
                "id": "evidence-assistant-1",
                "kind": "evidence_packet",
                "title": "Evidence Packet",
                "trust_state": "trusted",
                "detail": "1 refs, 0 calculations, 0 gaps.",
                "source": "reevu",
            }
        ],
        approval_gates=[
            {
                "id": "run-1:calculate_breeding_value",
                "kind": "policy_sensitive_recommendation",
                "title": "Human approval gate",
                "status": "pending_review",
                "reason": "High-impact REEVU action requires human review before operational use.",
                "trust_state": "requires_review",
                "tool_display_name": "gblup.compute",
                "tool_name": "calculate_breeding_value",
                "authority_level": "canonical_reevu_trusted_surface",
                "records_touched": 12,
                "run_id": "run-1",
            }
        ],
        domain_lanes=[
            {
                "id": "breeding",
                "label": "Breeding",
                "status": "completed",
                "trust_state": "trusted",
                "evidence_count": 12,
                "services": ["breeding_value_service"],
            }
        ],
        evidence_envelope={"evidence_refs": ["trial:1"], "calculation_steps": [], "claims": []},
        retrieval_audit={"touched_tables": ["trials"]},
        plan_execution_summary={"steps": [{"domain": "breeding", "status": "completed"}]},
    )

    case_file, gates = await service.upsert_case_projection(projection)

    assert case_file.external_case_id == "reevu-case-run-1"
    assert case_file.status == "requires_review"
    assert case_file.run_ids == ["run-1"]
    assert case_file.domains == ["breeding"]
    assert len(gates) == 1
    assert gates[0].records_touched == 12

    run_event_result = await async_db_session.execute(select(ReevuRunEventJournal))
    assert run_event_result.scalar_one().event == "approval.requested"

    lane_result = await async_db_session.execute(select(ReevuExpertLaneState))
    assert lane_result.scalar_one().lane_id == "breeding"

    profiled = await service.ingest_artifact(
        "reevu-case-run-1",
        ReevuArtifactIngestionRequest(
            artifact_id="upload-variety-csv",
            kind="csv",
            file_name="varieties.csv",
            mime_type="text/csv",
            size_bytes=42,
            metadata={"content_preview": "name,yield\nA,10\nB,12\n"},
        ),
    )
    assert profiled.ingestion_status == "profiled"
    assert profiled.authority_state == "task_context"
    assert profiled.summary["row_estimate"] == 2

    uploaded = await service.ingest_uploaded_artifact(
        "reevu-case-run-1",
        file_name="trial-protocol.pdf",
        mime_type="application/pdf",
        content=b"%PDF-reevu-test",
    )
    assert uploaded.kind == "pdf"
    assert uploaded.content_hash.startswith("sha256:")

    connectors = await service.list_connector_tools()
    assert any(connector.connector_id == "weather.enrich" and connector.trust_state == "partial" for connector in connectors)

    playbooks = await service.list_playbook_definitions()
    assert {playbook["id"] for playbook in playbooks} >= {"compare-varieties", "seed-inventory-risk"}

    playbook_run = await service.start_playbook_run("reevu-case-run-1", "compare-varieties")
    assert playbook_run.status == "planned"
    assert playbook_run.lanes == ["breeding", "phenotyping", "seed_operations"]

    blocked_receipt = await service.record_approval_execution(
        "run-1:calculate_breeding_value",
        ReevuApprovalExecutionRequest(
            action="execute",
            idempotency_key="idem-run-1-execute-before-approval",
            rollback_strategy="No mutation was performed; nothing to roll back.",
        ),
    )
    assert blocked_receipt.execution_status == "blocked"

    same_receipt = await service.record_approval_execution(
        "run-1:calculate_breeding_value",
        ReevuApprovalExecutionRequest(
            action="execute",
            idempotency_key="idem-run-1-execute-before-approval",
        ),
    )
    assert same_receipt.id == blocked_receipt.id

    decided_gate = await service.record_approval_decision(
        "run-1:calculate_breeding_value",
        ReevuApprovalDecisionRequest(action="approved", rationale="Reviewed against source evidence."),
    )

    assert decided_gate.status == "approved"
    assert decided_gate.decided_by_user_id == int(test_user.id)

    queued_receipt = await service.record_approval_execution(
        "run-1:calculate_breeding_value",
        ReevuApprovalExecutionRequest(
            action="execute",
            idempotency_key="idem-run-1-execute-after-approval",
            rollback_strategy="Use the domain executor rollback receipt for any downstream mutation.",
            payload={"executor": "seed_operations"},
        ),
    )
    assert queued_receipt.execution_status == "queued"

    trust_review = await service.request_trust_promotion_review(
        ReevuTrustPromotionReviewRequest(
            surface_id="weather.enrich",
            surface_name="Weather enrichment",
            from_state="partial",
            requested_state="trusted",
            runtime_evidence={"sample_receipts": 0},
        ),
    )
    assert trust_review.status == "under_review"
    assert trust_review.docs_required == [
        "requires decision: REEVU cell ownership and trust-boundary promotion"
    ]

    await service.upsert_case_projection(projection)
    gate_result = await async_db_session.execute(
        select(ReevuApprovalGate).where(ReevuApprovalGate.approval_id == "run-1:calculate_breeding_value")
    )
    gate = gate_result.scalar_one()
    assert gate.status == "approved"

    decision_result = await async_db_session.execute(select(ReevuApprovalDecision))
    assert decision_result.scalar_one().action == "approved"

    dossier = await service.get_case_dossier("reevu-case-run-1")
    assert dossier is not None
    assert dossier["summary"]["tools_used"] == ["gblup.compute"]
    assert len(dossier["artifact_ingestions"]) == 2
    assert len(dossier["approval_execution_receipts"]) == 2

    assert len((await async_db_session.execute(select(ReevuArtifactIngestion))).scalars().all()) == 2
    assert (await async_db_session.execute(select(ReevuPlaybookRun))).scalar_one().playbook_id == "compare-varieties"
    assert len((await async_db_session.execute(select(ReevuConnectorTool))).scalars().all()) >= 1
    assert (await async_db_session.execute(select(ReevuTrustPromotionReview))).scalar_one().surface_id == "weather.enrich"
    assert len((await async_db_session.execute(select(ReevuApprovalExecutionReceipt))).scalars().all()) == 2
