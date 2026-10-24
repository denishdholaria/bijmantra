"""Stability AI Provider Package.

Supports Stability AI models:
- Stable Diffusion (image generation)
- Stable LM (text generation)
- Stable Video Diffusion (video)
Via their API which is partially OpenAI-compatible.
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
from app.modules.ai.adapters.protocols import OpenAICompatibleProtocol
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)

PROVIDER_NAME = "stability"


@dataclass
class StabilityProviderOptions:
    """Stability AI-specific provider options."""

    # Stability-specific parameters
    style_preset: Optional[str] = None
    clip_guidance_preset: Optional[str] = None
    sampler: Optional[str] = None
    steps: Optional[int] = None
    cfg_scale: Optional[float] = None
    seed: Optional[int] = None


class StabilityProvider:
    """Configured Stability AI provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        self._protocol = OpenAICompatibleProtocol(
            base_url=settings.base_url or "https://api.stability.ai/v1",
            provider_name=PROVIDER_NAME,
        )
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: StabilityProviderOptions | None = None) -> LanguageModel:
        """Create a Stability model."""
        return self._factory.create_model(model_id, options)


def configure(
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: StabilityProviderOptions | None = None,
) -> StabilityProvider:
    """Configure a Stability AI provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=base_url or "https://api.stability.ai/v1",
        default_options=default_options.__dict__ if default_options else {},
    )
    return StabilityProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> LanguageModel:
    """Create a Stability model directly."""
    provider = configure(
        api_key=api_key,
        base_url=base_url,
        get_client=get_client,
    )
    return provider.model(model_id)


# Default provider instance
def _default_get_client() -> Awaitable[Any]:
    from app.core.http_client import get_async_client
    return get_async_client()


try:
    from app.core.config import settings

    if settings.STABILITY_API_KEY:
        _default_provider = configure(
            api_key=settings.STABILITY_API_KEY,
            get_client=_default_get_client,
        )
    else:
        _default_provider = None
except Exception:
    _default_provider = None

provider = _default_provider