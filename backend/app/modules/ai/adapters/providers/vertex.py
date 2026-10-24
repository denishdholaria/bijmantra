"""Google Vertex AI Provider Package.

Supports Gemini models via Vertex AI with multiple API variants:
- Chat (generateContent)
- Streaming (streamGenerateContent)
- Responses API style
"""

from __future__ import annotations

import logging
from collections.abc import Awaitable, Callable
from dataclasses import dataclass
from typing import Any, Optional

from app.modules.ai.adapters.provider_package import (
    LanguageModel,
    ProtocolLanguageModel,
    ProtocolModelFactory,
    ProviderSettings,
)
from app.modules.ai.adapters.protocols import GoogleGeminiProtocol
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)

PROVIDER_NAME = "vertex"


@dataclass
class VertexProviderOptions:
    """Vertex AI-specific provider options."""

    project_id: Optional[str] = None
    location: str = "us-central1"
    top_p: Optional[float] = None
    top_k: Optional[int] = None
    candidate_count: int = 1
    use_responses_api: bool = False


class VertexProvider:
    """Configured Google Vertex AI provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        project_id = settings.default_options.get("project_id")
        location = settings.default_options.get("location", "us-central1")

        if project_id:
            base_url = f"https://{location}-aiplatform.googleapis.com/v1/projects/{project_id}/locations/{location}/publishers/google/models"
        else:
            base_url = settings.base_url or f"https://{location}-aiplatform.googleapis.com/v1"

        self._protocol = GoogleGeminiProtocol(base_url=base_url)
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: VertexProviderOptions | None = None) -> LanguageModel:
        """Create a Vertex AI model."""
        return self._factory.create_model(model_id, options)


def configure(
    *,
    api_key: Optional[str] = None,
    project_id: Optional[str] = None,
    location: str = "us-central1",
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: VertexProviderOptions | None = None,
) -> VertexProvider:
    """Configure a Vertex AI provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=None,  # Built dynamically
        default_options=default_options.__dict__ if default_options else {},
    )
    return VertexProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: Optional[str] = None,
    project_id: Optional[str] = None,
    location: str = "us-central1",
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> LanguageModel:
    """Create a Vertex AI model directly."""
    provider = configure(
        api_key=api_key,
        project_id=project_id,
        location=location,
        get_client=get_client,
    )
    return provider.model(model_id)


# Default provider instance
def _default_get_client() -> Awaitable[Any]:
    from app.core.http_client import get_async_client
    return get_async_client()


try:
    from app.core.config import settings

    if settings.GOOGLE_VERTEX_PROJECT_ID:
        _default_provider = configure(
            project_id=settings.GOOGLE_VERTEX_PROJECT_ID,
            location=getattr(settings, "GOOGLE_VERTEX_LOCATION", "us-central1"),
            get_client=_default_get_client,
        )
    else:
        _default_provider = None
except Exception:
    _default_provider = None

provider = _default_provider