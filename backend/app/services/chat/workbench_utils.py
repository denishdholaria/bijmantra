"""Pure helper functions for REEVU workbench persistence."""

from __future__ import annotations

import hashlib
from collections.abc import Iterable
from datetime import UTC, datetime
from typing import Any

from app.schemas.reevu_workbench import ReevuArtifactIngestionRequest


def now_utc() -> datetime:
    return datetime.now(UTC)


def coerce_json_dict(value: Any) -> dict[str, Any] | None:
    return value if isinstance(value, dict) else None


def case_id_for_run(run_id: str | None) -> str:
    return f"reevu-case-{run_id or 'unknown-run'}"


def dedupe_strings(values: Iterable[Any]) -> list[str]:
    result: list[str] = []
    seen: set[str] = set()
    for value in values:
        if not isinstance(value, str) or not value:
            continue
        if value not in seen:
            seen.add(value)
            result.append(value)
    return result


def short_hash(value: str) -> str:
    return hashlib.sha256(value.encode("utf-8")).hexdigest()[:24]


def coerce_datetime(value: Any) -> datetime | None:
    if isinstance(value, datetime):
        return value
    if isinstance(value, str):
        try:
            normalized = value.replace("Z", "+00:00")
            parsed = datetime.fromisoformat(normalized)
            return parsed if parsed.tzinfo else parsed.replace(tzinfo=UTC)
        except ValueError:
            return None
    return None


def snapshot_trust_state(envelope: dict[str, Any] | None) -> str:
    if not envelope:
        return "missing_authority"
    if envelope.get("evidence_refs"):
        return "trusted"
    if envelope.get("calculation_steps"):
        return "partial"
    return "missing_authority"


def artifact_profile(request: ReevuArtifactIngestionRequest) -> dict[str, Any]:
    metadata = request.metadata or {}
    preview = metadata.get("content_preview")
    row_estimate: int | None = None
    if isinstance(preview, str) and request.kind in {"csv", "generated_table"}:
        non_empty_lines = [line for line in preview.splitlines() if line.strip()]
        row_estimate = max(len(non_empty_lines) - 1, 0) if non_empty_lines else 0

    return {
        "detected_kind": request.kind,
        "file_name": request.file_name,
        "mime_type": request.mime_type,
        "size_bytes": request.size_bytes,
        "preview_available": isinstance(preview, str) and bool(preview),
        "preview_truncated": bool(metadata.get("preview_truncated")),
        "row_estimate": row_estimate,
        "authority_note": "User uploads remain task context until a human-reviewed ingestion promotes them.",
    }


def artifact_kind_for_upload(file_name: str | None, mime_type: str | None) -> str:
    name = (file_name or "").lower()
    mime = (mime_type or "").lower()
    if name.endswith((".csv", ".tsv")) or "csv" in mime:
        return "csv"
    if name.endswith(".pdf") or "pdf" in mime:
        return "pdf"
    if name.endswith((".md", ".txt", ".json", ".yaml", ".yml")) or mime.startswith("text/"):
        return "uploaded_file"
    return "uploaded_file"
