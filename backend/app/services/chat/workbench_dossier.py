"""Dossier summary construction for REEVU advisory cases."""

from __future__ import annotations

from typing import Any

from app.models.reevu_workbench import (
    ReevuApprovalDecision,
    ReevuApprovalGate,
    ReevuCaseArtifact,
    ReevuCaseEvidenceSnapshot,
    ReevuCaseFile,
    ReevuCaseMessage,
    ReevuRunEventJournal,
)
from app.services.chat.workbench_utils import dedupe_strings as _dedupe_strings


def build_dossier_summary(
    *,
    case_file: ReevuCaseFile,
    messages: list[ReevuCaseMessage],
    run_events: list[ReevuRunEventJournal],
    artifacts: list[ReevuCaseArtifact],
    evidence_snapshots: list[ReevuCaseEvidenceSnapshot],
    approval_gates: list[ReevuApprovalGate],
    approval_decisions: list[ReevuApprovalDecision],
) -> dict[str, Any]:
    """Build a compact, serializable decision summary for one advisory case."""

    tools_used = _dedupe_strings(
        event.tool_display_name or event.tool_name for event in run_events if event.tool_display_name or event.tool_name
    )
    approval_status_counts: dict[str, int] = {}
    for gate in approval_gates:
        approval_status_counts[gate.status] = approval_status_counts.get(gate.status, 0) + 1

    latest_recommendation = next(
        (
            artifact
            for artifact in reversed(artifacts)
            if artifact.kind in {"recommendation", "protocol_draft", "comparison", "evidence_packet"}
        ),
        None,
    )
    evidence_ref_count = 0
    gap_count = 0
    for snapshot in evidence_snapshots:
        envelope = snapshot.evidence_envelope or {}
        refs = envelope.get("evidence_refs")
        if isinstance(refs, list):
            evidence_ref_count += len(refs)
        gaps = envelope.get("missing_evidence_signals")
        if isinstance(gaps, list):
            gap_count += len(gaps)
        uncertainty = envelope.get("uncertainty")
        if isinstance(uncertainty, dict) and isinstance(uncertainty.get("missing_data"), list):
            gap_count += len(uncertainty["missing_data"])

    final_decision = approval_decisions[-1].action if approval_decisions else None
    first_user_message = next((message.content for message in messages if message.role == "user"), None)
    return {
        "question": first_user_message or case_file.latest_user_message,
        "tools_used": tools_used,
        "evidence_ref_count": evidence_ref_count,
        "gap_count": gap_count,
        "recommendation": latest_recommendation.detail if latest_recommendation else None,
        "recommendation_artifact_id": latest_recommendation.artifact_id if latest_recommendation else None,
        "approval_status_counts": approval_status_counts,
        "final_decision": final_decision,
        "message_count": len(messages),
        "run_event_count": len(run_events),
        "artifact_count": len(artifacts),
    }
