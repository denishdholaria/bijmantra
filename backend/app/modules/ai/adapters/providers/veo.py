"""Google Veo Video Provider Package.

Supports Google Veo 2.0 video generation via Vertex AI.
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
from app.modules.ai.adapters.protocols import VeoVideoProtocol
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)

PROVIDER_NAME = "veo"


@dataclass
class VeoProviderOptions:
    """Veo-specific provider options."""

    project_id: Optional[str] = None
    location: str = "us-central1"
    person_generation: str = "allow_adult"  # "allow_adult", "dont_allow"
    safety_filter_level: str = "block_some"  # "block_some", "block_few", "block_most"
    model: str = "veo-2.0"


class VeoProvider:
    """Configured Google Veo video provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        project_id = settings.default_options.get("project_id")
        location = settings.default_options.get("location", "us-central1")
        model = settings.default_options.get("model", "veo-2.0")

        if not project_id:
            raise ValueError("Veo provider requires project_id")

        self._protocol = VeoVideoProtocol(project_id, location, model)
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: VeoProviderOptions | None = None) -> LanguageModel:
        """Create a Veo video model."""
        return self._factory.create_model(model_id, options)


def configure(
    *,
    api_key: Optional[str] = None,
    project_id: str,
    location: str = "us-central1",
    model: str = "veo-2.0",
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: VeoProviderOptions | None = None,
) -> VeoProvider:
    """Configure a Google Veo video provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=None,  # Built dynamically in protocol
        default_options={
            "project_id": project_id,
            "location": location,
            "model": model,
            **(default_options.__dict__ if default_options else {}),
        },
    )
    return VeoProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: Optional[str] = None,
    project_id: str,
    location: str = "us-central1",
    model: str = "veo-2.0",
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> LanguageModel:
    """Create a Veo video model directly."""
    provider = configure(
        api_key=api_key,
        project_id=project_id,
        location=location,
        model=model,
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
            model=getattr(settings, "VEO_MODEL", "veo-2.0"),
            get_client=_default_get_client,
        )
    else:
        _default_provider = None
except Exception:
    _default_provider = None

provider = _default_provider