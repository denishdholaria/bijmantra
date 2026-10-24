"""Media/Asset System for Scientific Artifacts.

Ported from OpenCode's Media system. Handles images, video, audio, documents,
and scientific data uniformly with provider-agnostic references.

Key concepts:
- Source: bytes | base64 | url | ref (provider file ID)
- Asset: lazy-loaded, cached, with materialize() for persistence
- MediaClient: generate, stream, start/resume for async generation
"""

from __future__ import annotations

import base64
import hashlib
import logging
import mimetypes
import uuid
from dataclasses import dataclass, field
from datetime import datetime
from enum import Enum
from typing import Any, Literal, Optional, Union
from urllib.parse import urlparse

import aiohttp

logger = logging.getLogger(__name__)


class MediaKind(str, Enum):
    IMAGE = "image"
    VIDEO = "video"
    AUDIO = "audio"
    DOCUMENT = "document"
    DATA = "data"  # Scientific data (CSV, JSON, HDF5, etc.)
    OTHER = "other"


def kind_of(media_type: str) -> MediaKind:
    """Determine media kind from MIME type."""
    lower = media_type.lower()
    if lower.startswith("image/"):
        return MediaKind.IMAGE
    if lower.startswith("video/"):
        return MediaKind.VIDEO
    if lower.startswith("audio/"):
        return MediaKind.AUDIO
    if lower == "application/pdf" or lower.startswith("text/"):
        return MediaKind.DOCUMENT
    if lower in ("application/json", "text/csv", "application/x-hdf5", "application/octet-stream"):
        return MediaKind.DATA
    return MediaKind.OTHER


# ---------------------------------------------------------------------------
# Source Types (serializable wire format)
# ---------------------------------------------------------------------------

SourceType = Literal["bytes", "base64", "url", "ref"]


@dataclass
class BytesSource:
    type: Literal["bytes"] = "bytes"
    data: bytes = field(default_factory=bytes)
    media_type: str = "application/octet-stream"


@dataclass
class Base64Source:
    type: Literal["base64"] = "base64"
    data: str = ""
    media_type: str = "application/octet-stream"


@dataclass
class UrlSource:
    type: Literal["url"] = "url"
    url: str = ""
    media_type: Optional[str] = None
    expires_at: Optional[int] = None  # Epoch milliseconds


@dataclass
class RefSource:
    type: Literal["ref"] = "ref"
    provider: str = ""
    id: str = ""
    media_type: Optional[str] = None


Source = Union[BytesSource, Base64Source, UrlSource, RefSource]


# ---------------------------------------------------------------------------
# Asset Info (container-independent metadata)
# ---------------------------------------------------------------------------

@dataclass
class AssetInfo:
    """Container-independent facts about the payload."""

    width: Optional[int] = None
    height: Optional[int] = None
    duration_seconds: Optional[float] = None
    sample_rate: Optional[int] = None
    channels: Optional[int] = None
    encoding: Optional[str] = None
    format: Optional[str] = None
    # Scientific data specific
    shape: Optional[tuple[int, ...]] = None
    dtype: Optional[str] = None
    columns: Optional[list[str]] = None


@dataclass
class ProviderNotice:
    """Provider-side partial result or notice."""

    type: Literal["moderated", "filtered", "truncated", "other"] = "other"
    message: str = ""
    provider_metadata: Optional[dict[str, Any]] = None


# ---------------------------------------------------------------------------
# Asset Class
# ---------------------------------------------------------------------------

class Asset:
    """Media asset with lazy loading and caching."""

    def __init__(
        self,
        source: Source,
        info: Optional[AssetInfo] = None,
        provider_metadata: Optional[dict[str, Any]] = None,
        headers: Optional[dict[str, str]] = None,  # Transient download credentials
    ) -> None:
        self.source = source
        self.info = info
        self.provider_metadata = provider_metadata
        self.headers = headers  # Runtime only, never serialized

        # Derived
        self.media_type = (
            source.media_type
            or (source.type == "bytes" and self._detect_media_type(source.data))
            or "application/octet-stream"
        )
        self.kind = kind_of(self.media_type)

        # Cached derived forms
        self._bytes: Optional[bytes] = None
        self._base64: Optional[str] = None

    @staticmethod
    def _detect_media_type(data: bytes) -> Optional[str]:
        """Sniff media type from magic bytes."""
        if data.startswith(b"\x89PNG\r\n\x1a\n"):
            return "image/png"
        if data.startswith(b"\xff\xd8\xff"):
            return "image/jpeg"
        if data.startswith(b"GIF87a") or data.startswith(b"GIF89a"):
            return "image/gif"
        if data.startswith(b"RIFF") and data[8:12] == b"WEBP":
            return "image/webp"
        if data.startswith(b"%PDF"):
            return "application/pdf"
        return None

    # -----------------------------------------------------------------------
    # Inline payload (for protocols that embed base64/data URLs)
    # -----------------------------------------------------------------------

    def inline(self) -> Optional[dict[str, str]]:
        """Return inline payload without effects."""
        source = self.source
        if source.type not in ("bytes", "base64"):
            return None

        base64_data = source.data if source.type == "base64" else (self._base64 or base64.b64encode(source.data).decode())
        mime = self.media_type.lower()
        return {
            "mime": mime,
            "base64": base64_data,
            "data_url": f"data:{mime};base64,{base64_data}",
        }

    # -----------------------------------------------------------------------
    # Async payload access
    # -----------------------------------------------------------------------

    async def bytes(self) -> bytes:
        """Decoded payload; downloads URL sources and caches."""
        if self._bytes is not None:
            return self._bytes

        source = self.source
        if source.type == "bytes":
            self._bytes = source.data
            return self._bytes

        if source.type == "base64":
            self._bytes = base64.b64decode(source.data)
            return self._bytes

        if source.type == "ref":
            raise ValueError(f"Cannot materialize provider ref {source.provider}:{source.id}")

        # URL source - download
        self._bytes = await self._download_url(source.url, self.headers)
        return self._bytes

    async def base64(self) -> str:
        """Base64 encoded payload."""
        if self._base64 is not None:
            return self._base64
        data = await self.bytes()
        self._base64 = base64.b64encode(data).decode()
        return self._base64

    async def data_url(self) -> str:
        """Data URL for embedding."""
        b64 = await self.base64()
        return f"data:{self.media_type};base64,{b64}"

    async def _download_url(self, url: str, headers: Optional[dict[str, str]]) -> bytes:
        """Download URL with optional headers."""
        async with aiohttp.ClientSession() as session:
            async with session.get(url, headers=headers) as response:
                if response.status != 200:
                    raise ValueError(f"Failed to download {url}: {response.status}")
                return await response.read()

    # -----------------------------------------------------------------------
    # Serialization
    # -----------------------------------------------------------------------

    def to_json(self) -> dict[str, Any]:
        """JSON-serializable form (bytes sources as base64)."""
        source = self.source
        if source.type == "bytes":
            source_dict = {**source.__dict__, "data": base64.b64encode(source.data).decode()}
        else:
            source_dict = source.__dict__

        return {
            "source": source_dict,
            "info": self.info.__dict__ if self.info else None,
            "provider_metadata": self.provider_metadata,
        }

    @classmethod
    def from_json(cls, data: dict[str, Any]) -> "Asset":
        """Reconstruct from JSON."""
        source_data = data["source"]
        source_type = source_data["type"]

        if source_type == "bytes":
            source = BytesSource(data=base64.b64decode(source_data["data"]), media_type=source_data["media_type"])
        elif source_type == "base64":
            source = Base64Source(data=source_data["data"], media_type=source_data["media_type"])
        elif source_type == "url":
            source = UrlSource(
                url=source_data["url"],
                media_type=source_data.get("media_type"),
                expires_at=source_data.get("expires_at"),
            )
        elif source_type == "ref":
            source = RefSource(
                provider=source_data["provider"],
                id=source_data["id"],
                media_type=source_data.get("media_type"),
            )
        else:
            raise ValueError(f"Unknown source type: {source_type}")

        info = AssetInfo(**data["info"]) if data.get("info") else None
        return cls(source=source, info=info, provider_metadata=data.get("provider_metadata"))

    # -----------------------------------------------------------------------
    # Materialization (persist before URL expires)
    # -----------------------------------------------------------------------

    async def materialize(self) -> "Asset":
        """Pull URL sources into owned bytes before URL expires."""
        if self.source.type in ("bytes", "base64"):
            return self
        data = await self.bytes()
        return Asset.bytes(data, self.source.media_type, info=self.info, provider_metadata=self.provider_metadata)


# ---------------------------------------------------------------------------
# Asset Constructors
# ---------------------------------------------------------------------------

def asset_bytes(
    data: bytes,
    media_type: Optional[str] = None,
    info: Optional[AssetInfo] = None,
    provider_metadata: Optional[dict[str, Any]] = None,
) -> Asset:
    """Create asset from raw bytes."""
    detected = media_type or Asset._detect_media_type(data) or "application/octet-stream"
    return Asset(BytesSource(data=data, media_type=detected), info=info, provider_metadata=provider_metadata)


def asset_base64(
    data: str,
    media_type: str,
    info: Optional[AssetInfo] = None,
    provider_metadata: Optional[dict[str, Any]] = None,
) -> Asset:
    """Create asset from base64 string."""
    return Asset(Base64Source(data=data, media_type=media_type), info=info, provider_metadata=provider_metadata)


def asset_url(
    url: str,
    media_type: Optional[str] = None,
    expires_at: Optional[int] = None,
    info: Optional[AssetInfo] = None,
    provider_metadata: Optional[dict[str, Any]] = None,
    headers: Optional[dict[str, str]] = None,
) -> Asset:
    """Create asset from URL."""
    return Asset(
        UrlSource(url=url, media_type=media_type, expires_at=expires_at),
        info=info,
        provider_metadata=provider_metadata,
        headers=headers,
    )


def asset_ref(
    provider: str,
    id: str,
    media_type: Optional[str] = None,
    info: Optional[AssetInfo] = None,
    provider_metadata: Optional[dict[str, Any]] = None,
) -> Asset:
    """Create asset from provider reference (file ID)."""
    return Asset(RefSource(provider=provider, id=id, media_type=media_type), info=info, provider_metadata=provider_metadata)


def parse_data_url(data_url: str, info: Optional[AssetInfo] = None, provider_metadata: Optional[dict] = None) -> Optional[Asset]:
    """Parse data:<mime>;base64,<data> URL."""
    if not data_url.startswith("data:"):
        return None
    try:
        # data:mime;base64,data
        header, data = data_url.split(",", 1)
        mime = header.split(";")[0][5:]  # Remove "data:"
        return asset_base64(data, mime, info=info, provider_metadata=provider_metadata)
    except Exception:
        return None


async def asset_file(
    path: str,
    info: Optional[AssetInfo] = None,
    provider_metadata: Optional[dict[str, Any]] = None,
) -> Asset:
    """Read file and create asset."""
    import aiofiles
    async with aiofiles.open(path, "rb") as f:
        data = await f.read()
    media_type, _ = mimetypes.guess_type(path)
    return asset_bytes(data, media_type, info=info, provider_metadata=provider_metadata)


async def write_asset(asset: Asset, path: str) -> None:
    """Write asset to file."""
    import aiofiles
    data = await asset.bytes()
    async with aiofiles.open(path, "wb") as f:
        await f.write(data)


# ---------------------------------------------------------------------------
# Media Request/Response (for generation)
# ---------------------------------------------------------------------------

@dataclass
class GenerationOptions:
    """Options for media generation."""

    aspect_ratio: Optional[str] = None  # "16:9", "1:1", etc.
    quality: Optional[str] = None  # "low", "medium", "high", "hd"
    duration_seconds: Optional[float] = None  # For video
    fps: Optional[int] = None
    style: Optional[str] = None
    negative_prompt: Optional[str] = None
    seed: Optional[int] = None
    provider_options: dict[str, Any] = field(default_factory=dict)


@dataclass
class MediaRequest:
    """Request for media generation."""

    prompt: str
    model: str
    provider: str
    options: GenerationOptions = field(default_factory=GenerationOptions)
    # For image/video editing
    input_assets: list[Asset] = field(default_factory=list)
    mask_asset: Optional[Asset] = None


@dataclass
class MediaResponse:
    """Response from media generation."""

    assets: list[Asset]
    usage: Optional[dict[str, Any]] = None
    notices: list[ProviderNotice] = field(default_factory=list)
    provider_metadata: Optional[dict[str, Any]] = None


# ---------------------------------------------------------------------------
# Media Route (protocol abstraction)
# ---------------------------------------------------------------------------

class MediaRoute:
    """Abstract media generation route."""

    def __init__(self, provider: str, model: str, base_url: str, api_key: Optional[str] = None) -> None:
        self.provider = provider
        self.model = model
        self.base_url = base_url
        self.api_key = api_key

    @property
    def kind(self) -> Literal["stream", "queued", "inline"]:
        """Route kind: stream (SSE), queued (async with polling), inline (sync)."""
        return "inline"

    async def generate(self, request: MediaRequest) -> MediaResponse:
        """Generate media synchronously."""
        raise NotImplementedError

    async def stream(self, request: MediaRequest):
        """Stream generation progress."""
        raise NotImplementedError

    async def start(self, request: MediaRequest) -> str:
        """Start async generation, return token."""
        raise NotImplementedError

    async def resume(self, token: str) -> MediaResponse:
        """Resume async generation."""
        raise NotImplementedError


# ---------------------------------------------------------------------------
# Media Client (facade)
# ---------------------------------------------------------------------------

class MediaClient:
    """High-level media client dispatching to routes."""

    def __init__(self) -> None:
        self.routes: dict[str, MediaRoute] = {}

    def register_route(self, route: MediaRoute) -> None:
        key = f"{route.provider}:{route.model}"
        self.routes[key] = route

    def get_route(self, provider: str, model: str) -> Optional[MediaRoute]:
        return self.routes.get(f"{provider}:{model}")

    async def generate(self, request: MediaRequest) -> MediaResponse:
        route = self.get_route(request.provider, request.model)
        if not route:
            raise ValueError(f"No route for {request.provider}/{request.model}")
        return await route.generate(request)

    async def stream(self, request: MediaRequest):
        route = self.get_route(request.provider, request.model)
        if not route:
            raise ValueError(f"No route for {request.provider}/{request.model}")
        async for chunk in route.stream(request):
            yield chunk

    async def start(self, request: MediaRequest) -> str:
        route = self.get_route(request.provider, request.model)
        if not route:
            raise ValueError(f"No route for {request.provider}/{request.model}")
        return await route.start(request)

    async def resume(self, provider: str, model: str, token: str) -> MediaResponse:
        route = self.get_route(provider, model)
        if not route:
            raise ValueError(f"No route for {provider}/{model}")
        return await route.resume(token)


# Global client instance
media_client = MediaClient()


__all__ = [
    "MediaKind",
    "kind_of",
    "Source",
    "BytesSource",
    "Base64Source",
    "UrlSource",
    "RefSource",
    "AssetInfo",
    "ProviderNotice",
    "Asset",
    "asset_bytes",
    "asset_base64",
    "asset_url",
    "asset_ref",
    "parse_data_url",
    "asset_file",
    "write_asset",
    "GenerationOptions",
    "MediaRequest",
    "MediaResponse",
    "MediaRoute",
    "MediaClient",
    "media_client",
]