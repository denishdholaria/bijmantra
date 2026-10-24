"""REEVU workbench case-file and approval-gate API."""

from __future__ import annotations

from fastapi import APIRouter, Depends, File, HTTPException, Query, UploadFile, status
from sqlalchemy.ext.asyncio import AsyncSession

from app.models.core import User
from app.schemas.reevu_workbench import (
    ReevuApprovalDecisionRequest,
    ReevuApprovalExecutionReceiptResponse,
    ReevuApprovalExecutionRequest,
    ReevuApprovalGateResponse,
    ReevuArtifactIngestionRequest,
    ReevuArtifactIngestionResponse,
    ReevuCaseDossierResponse,
    ReevuCaseFileResponse,
    ReevuConnectorToolResponse,
    ReevuExpertLaneStateResponse,
    ReevuPlaybookDefinitionResponse,
    ReevuPlaybookRunResponse,
    ReevuRunEventJournalResponse,
    ReevuTrustPromotionReviewRequest,
    ReevuTrustPromotionReviewResponse,
    ReevuWorkbenchProjectionIn,
    ReevuWorkbenchSyncResponse,
)
from app.services.chat.workbench_service import ReevuWorkbenchService
from brain.shared import get_current_user, get_tenant_db


router = APIRouter(prefix="/chat/workbench", tags=["REEVU Workbench"])


def _service(db: AsyncSession, current_user: User) -> ReevuWorkbenchService:
    return ReevuWorkbenchService(
        db,
        organization_id=int(current_user.organization_id),
        user_id=int(current_user.id),
    )


@router.get("/cases", response_model=list[ReevuCaseFileResponse])
async def list_reevu_case_files(
    limit: int = Query(default=25, ge=1, le=100),
    search: str | None = Query(default=None, min_length=1, max_length=255),
    status_filter: str | None = Query(default=None, alias="status"),
    trust_state: str | None = Query(default=None, max_length=64),
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """List recent tenant-scoped REEVU advisory cases."""
    return await _service(db, current_user).list_case_files(
        limit=limit,
        search=search,
        status=status_filter,
        trust_state=trust_state,
    )


@router.get("/cases/{case_id}", response_model=ReevuCaseFileResponse)
async def get_reevu_case_file(
    case_id: str,
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """Fetch one tenant-scoped REEVU advisory case by external case id."""
    case_file = await _service(db, current_user).get_case_file(case_id)
    if case_file is None:
        raise HTTPException(
            status_code=status.HTTP_404_NOT_FOUND, detail="REEVU case file not found"
        )
    return case_file


@router.get("/cases/{case_id}/dossier", response_model=ReevuCaseDossierResponse)
async def get_reevu_case_dossier(
    case_id: str,
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """Fetch a clean evidence dossier for one REEVU advisory case."""
    dossier = await _service(db, current_user).get_case_dossier(case_id)
    if dossier is None:
        raise HTTPException(
            status_code=status.HTTP_404_NOT_FOUND, detail="REEVU case file not found"
        )
    return dossier


@router.get("/cases/{case_id}/run-events", response_model=list[ReevuRunEventJournalResponse])
async def list_reevu_case_run_events(
    case_id: str,
    limit: int = Query(default=200, ge=1, le=500),
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """List first-class ReevuRun journal events for a case."""
    return await _service(db, current_user).list_run_events(external_case_id=case_id, limit=limit)


@router.post("/cases/{case_id}/artifacts/ingest", response_model=ReevuArtifactIngestionResponse)
async def ingest_reevu_case_artifact(
    case_id: str,
    request: ReevuArtifactIngestionRequest,
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """Profile an uploaded or generated artifact as scoped task context."""
    try:
        return await _service(db, current_user).ingest_artifact(case_id, request)
    except ValueError as exc:
        if str(exc) == "case_not_found":
            raise HTTPException(
                status_code=status.HTTP_404_NOT_FOUND, detail="REEVU case file not found"
            ) from exc
        raise


@router.post("/cases/{case_id}/artifacts/upload", response_model=ReevuArtifactIngestionResponse)
async def upload_reevu_case_artifact(
    case_id: str,
    file: UploadFile = File(...),
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """Upload and profile a file as scoped REEVU task context."""
    content = await file.read()
    if len(content) > 10 * 1024 * 1024:
        raise HTTPException(
            status_code=status.HTTP_413_REQUEST_ENTITY_TOO_LARGE,
            detail="REEVU artifact uploads are limited to 10 MB.",
        )
    try:
        return await _service(db, current_user).ingest_uploaded_artifact(
            case_id,
            file_name=file.filename or "reevu-upload",
            mime_type=file.content_type,
            content=content,
        )
    except ValueError as exc:
        if str(exc) == "case_not_found":
            raise HTTPException(
                status_code=status.HTTP_404_NOT_FOUND, detail="REEVU case file not found"
            ) from exc
        raise


@router.get("/cases/{case_id}/expert-lanes", response_model=list[ReevuExpertLaneStateResponse])
async def list_reevu_case_expert_lanes(
    case_id: str,
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """List persisted multi-expert reasoning lanes for a case."""
    return await _service(db, current_user).list_expert_lanes(case_id)


@router.post(
    "/cases/{case_id}/playbooks/{playbook_id}/runs", response_model=ReevuPlaybookRunResponse
)
async def start_reevu_playbook_run(
    case_id: str,
    playbook_id: str,
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """Start an executable REEVU playbook run for a case."""
    try:
        return await _service(db, current_user).start_playbook_run(case_id, playbook_id)
    except ValueError as exc:
        if str(exc) == "case_not_found":
            raise HTTPException(
                status_code=status.HTTP_404_NOT_FOUND, detail="REEVU case file not found"
            ) from exc
        if str(exc) == "playbook_not_found":
            raise HTTPException(
                status_code=status.HTTP_404_NOT_FOUND, detail="REEVU playbook not found"
            ) from exc
        raise


@router.get("/connectors", response_model=list[ReevuConnectorToolResponse])
async def list_reevu_connector_tools(
    enabled_only: bool = Query(default=True),
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """List backend-authoritative REEVU connector/tool registry entries."""
    return await _service(db, current_user).list_connector_tools(enabled_only=enabled_only)


@router.get("/playbooks", response_model=list[ReevuPlaybookDefinitionResponse])
async def list_reevu_playbooks(
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """List executable REEVU playbook definitions."""
    return await _service(db, current_user).list_playbook_definitions()


@router.get("/trust-reviews", response_model=list[ReevuTrustPromotionReviewResponse])
async def list_reevu_trust_reviews(
    limit: int = Query(default=50, ge=1, le=100),
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """List formal REEVU trust-promotion review records."""
    return await _service(db, current_user).list_trust_reviews(limit=limit)


@router.post("/trust-reviews", response_model=ReevuTrustPromotionReviewResponse)
async def request_reevu_trust_review(
    request: ReevuTrustPromotionReviewRequest,
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """Create a formal trust-promotion review without changing runtime trust state."""
    return await _service(db, current_user).request_trust_promotion_review(request)


@router.put("/cases/{case_id}", response_model=ReevuWorkbenchSyncResponse)
async def sync_reevu_case_file(
    case_id: str,
    projection: ReevuWorkbenchProjectionIn,
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """Persist the current browser workbench projection as a durable case file."""
    if projection.case_file.id != case_id:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Path case id must match projection.case_file.id",
        )

    case_file, approval_gates = await _service(db, current_user).upsert_case_projection(projection)
    return ReevuWorkbenchSyncResponse(case_file=case_file, approval_gates=approval_gates)


@router.get("/approvals", response_model=list[ReevuApprovalGateResponse])
async def list_reevu_approval_gates(
    case_id: str | None = Query(default=None),
    status_filter: str | None = Query(default=None, alias="status"),
    limit: int = Query(default=50, ge=1, le=100),
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """List tenant-scoped REEVU approval gates."""
    return await _service(db, current_user).list_approval_gates(
        case_external_id=case_id,
        status=status_filter,
        limit=limit,
    )


@router.post("/approvals/{approval_id}/decision", response_model=ReevuApprovalGateResponse)
async def record_reevu_approval_decision(
    approval_id: str,
    decision: ReevuApprovalDecisionRequest,
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """Record a durable human decision for a REEVU approval gate."""
    try:
        return await _service(db, current_user).record_approval_decision(approval_id, decision)
    except ValueError as exc:
        if str(exc) == "approval_not_found":
            raise HTTPException(
                status_code=status.HTTP_404_NOT_FOUND,
                detail="REEVU approval gate not found",
            ) from exc
        raise


@router.post(
    "/approvals/{approval_id}/execution", response_model=ReevuApprovalExecutionReceiptResponse
)
async def record_reevu_approval_execution(
    approval_id: str,
    request: ReevuApprovalExecutionRequest,
    db: AsyncSession = Depends(get_tenant_db),
    current_user: User = Depends(get_current_user),
):
    """Record idempotent execution-control receipt for an approval-gated action."""
    try:
        return await _service(db, current_user).record_approval_execution(approval_id, request)
    except ValueError as exc:
        if str(exc) == "approval_not_found":
            raise HTTPException(
                status_code=status.HTTP_404_NOT_FOUND,
                detail="REEVU approval gate not found",
            ) from exc
        raise
