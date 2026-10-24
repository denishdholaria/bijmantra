"""Artifact ingestion and case-artifact persistence for the REEVU workbench."""

from __future__ import annotations

import hashlib

from sqlalchemy import select

from app.models.reevu_workbench import ReevuArtifactIngestion, ReevuCaseArtifact, ReevuCaseFile
from app.schemas.reevu_workbench import ReevuArtifactIngestionRequest, ReevuWorkbenchProjectionIn
from app.services.chat.workbench_utils import artifact_kind_for_upload as _artifact_kind_for_upload
from app.services.chat.workbench_utils import artifact_profile as _artifact_profile
from app.services.chat.workbench_utils import short_hash as _short_hash


class ReevuWorkbenchArtifactMixin:
    """Artifact upload, ingestion, and projection reconciliation operations."""

    async def ingest_artifact(
        self,
        external_case_id: str,
        request: ReevuArtifactIngestionRequest,
    ) -> ReevuArtifactIngestion:
        case_file = await self._get_case_file(external_case_id)
        if case_file is None:
            raise ValueError("case_not_found")

        ingestion_id = f"ingest-{_short_hash(f'{self.organization_id}:{case_file.id}:{request.artifact_id}')}"
        stmt = select(ReevuArtifactIngestion).where(
            ReevuArtifactIngestion.organization_id == self.organization_id,
            ReevuArtifactIngestion.ingestion_id == ingestion_id,
        )
        result = await self.db.execute(stmt)
        row = result.scalar_one_or_none()
        if row is None:
            row = ReevuArtifactIngestion(
                organization_id=self.organization_id,
                case_file_id=case_file.id,
                artifact_id=request.artifact_id[:255],
                ingestion_id=ingestion_id,
                kind=request.kind[:64],
                source=request.source,
                trust_state="user_provided" if request.source == "user" else "model_synthesis",
                ingestion_status="profiled",
                authority_state="task_context" if request.source == "user" else "requires_review",
                created_by_user_id=self.user_id,
            )
            self.db.add(row)

        row.case_file_id = case_file.id
        row.artifact_id = request.artifact_id[:255]
        row.kind = request.kind[:64]
        row.file_name = request.file_name[:512] if request.file_name else None
        row.mime_type = request.mime_type[:255] if request.mime_type else None
        row.size_bytes = request.size_bytes
        row.source = request.source
        row.content_hash = request.content_hash[:128] if request.content_hash else None
        row.trust_state = "user_provided" if request.source == "user" else "model_synthesis"
        row.ingestion_status = "profiled"
        row.authority_state = "task_context" if request.source == "user" else "requires_review"
        row.summary = _artifact_profile(request)
        row.artifact_metadata = request.metadata
        if row.created_by_user_id is None:
            row.created_by_user_id = self.user_id

        await self._ensure_case_artifact_from_ingestion(case_file, request)
        await self.db.flush()
        return row

    async def ingest_uploaded_artifact(
        self,
        external_case_id: str,
        *,
        file_name: str,
        mime_type: str | None,
        content: bytes,
    ) -> ReevuArtifactIngestion:
        content_hash = f"sha256:{hashlib.sha256(content).hexdigest()}"
        preview: str | None = None
        kind = _artifact_kind_for_upload(file_name, mime_type)
        if kind in {"csv", "uploaded_file"}:
            try:
                preview = content[:6000].decode("utf-8")
            except UnicodeDecodeError:
                preview = None

        return await self.ingest_artifact(
            external_case_id,
            ReevuArtifactIngestionRequest(
                artifact_id=f"upload-{_short_hash(f'{file_name}:{content_hash}')}",
                kind=kind,
                file_name=file_name,
                mime_type=mime_type,
                size_bytes=len(content),
                source="user",
                content_hash=content_hash,
                metadata={
                    "content_preview": preview,
                    "preview_truncated": preview is not None and len(content) > len(preview.encode("utf-8")),
                    "upload_channel": "multipart",
                },
            ),
        )

    async def _list_case_artifacts(self, case_file_id: int) -> list[ReevuCaseArtifact]:
        stmt = (
            select(ReevuCaseArtifact)
            .where(
                ReevuCaseArtifact.organization_id == self.organization_id,
                ReevuCaseArtifact.case_file_id == case_file_id,
            )
            .order_by(ReevuCaseArtifact.created_at.asc(), ReevuCaseArtifact.id.asc())
        )
        result = await self.db.execute(stmt)
        return list(result.scalars().all())

    async def _list_artifact_ingestions(self, case_file_id: int) -> list[ReevuArtifactIngestion]:
        stmt = (
            select(ReevuArtifactIngestion)
            .where(
                ReevuArtifactIngestion.organization_id == self.organization_id,
                ReevuArtifactIngestion.case_file_id == case_file_id,
            )
            .order_by(ReevuArtifactIngestion.created_at.desc(), ReevuArtifactIngestion.id.desc())
        )
        result = await self.db.execute(stmt)
        return list(result.scalars().all())

    async def _get_artifact(self, case_file_id: int, artifact_id: str) -> ReevuCaseArtifact | None:
        stmt = select(ReevuCaseArtifact).where(
            ReevuCaseArtifact.case_file_id == case_file_id,
            ReevuCaseArtifact.artifact_id == artifact_id,
        )
        result = await self.db.execute(stmt)
        return result.scalar_one_or_none()

    async def _upsert_artifacts(
        self,
        case_file: ReevuCaseFile,
        projection: ReevuWorkbenchProjectionIn,
    ) -> None:
        for artifact in projection.artifacts:
            row = await self._get_artifact(case_file.id, artifact.id)
            if row is None:
                row = ReevuCaseArtifact(
                    organization_id=self.organization_id,
                    case_file_id=case_file.id,
                    artifact_id=artifact.id,
                    kind=artifact.kind,
                    title=artifact.title,
                    trust_state=artifact.trust_state,
                    detail=artifact.detail,
                    source=artifact.source,
                )
                self.db.add(row)
            row.kind = artifact.kind[:64]
            row.title = artifact.title[:255]
            row.trust_state = artifact.trust_state[:64]
            row.detail = artifact.detail
            row.source = artifact.source[:64]
            row.artifact_metadata = artifact.metadata

    async def _ensure_case_artifact_from_ingestion(
        self,
        case_file: ReevuCaseFile,
        request: ReevuArtifactIngestionRequest,
    ) -> ReevuCaseArtifact:
        row = await self._get_artifact(case_file.id, request.artifact_id)
        if row is None:
            row = ReevuCaseArtifact(
                organization_id=self.organization_id,
                case_file_id=case_file.id,
                artifact_id=request.artifact_id[:255],
                kind=request.kind[:64],
                title=(request.file_name or request.artifact_id)[:255],
                trust_state="user_provided" if request.source == "user" else "model_synthesis",
                detail="Uploaded task context; not trusted evidence until formal review promotes it.",
                source=request.source,
                artifact_metadata=request.metadata,
            )
            self.db.add(row)
        row.kind = request.kind[:64]
        row.title = (request.file_name or request.artifact_id)[:255]
        row.trust_state = "user_provided" if request.source == "user" else "model_synthesis"
        row.source = request.source[:64]
        row.artifact_metadata = request.metadata
        return row
