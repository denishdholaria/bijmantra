"""Fal Video Provider Package.

Supports Fal AI video models (Fast-SVD, Stable Video Diffusion, etc.).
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
from app.modules.ai.adapters.protocols import FalVideoProtocol
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)

PROVIDER_NAME = "fal"


@dataclass
class FalProviderOptions:
    """Fal-specific provider options."""

    num_frames: int = 16
    guidance_scale: float = 7.5
    num_inference_steps: int = 50


class FalProvider:
    """Configured Fal video provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        model = settings.default_options.get("model", "fal-ai/fast-svd")
        self._protocol = FalVideoProtocol(model)
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: FalProviderOptions | None = None) -> LanguageModel:
        """Create a Fal video model."""
        return self._factory.create_model(model_id, options)


def configure(
    *,
    api_key: Optional[str] = None,
    model: str = "fal-ai/fast-svd",
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: FalProviderOptions | None = None,
) -> FalProvider:
    """Configure a Fal video provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=f"https://queue.fal.run/{model}",
        default_options=default_options.__dict__ if default_options else {},
    )
    return FalProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: Optional[str] = None,
    model: str = "fal-ai/fast-svd",
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> LanguageModel:
    """Create a Fal video model directly."""
    provider = configure(
        api_key=api_key,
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

    if settings.FAL_API_KEY:
        _default_provider = configure(
            api_key=settings.FAL_API_KEY,
            model=getattr(settings, "FAL_VIDEO_MODEL", "fal-ai/fast-svd"),
            get_client=_default_get_client,
        )
    else:
        _default_provider = None
except Exception:
    _default_provider = None

provider = _default_provider