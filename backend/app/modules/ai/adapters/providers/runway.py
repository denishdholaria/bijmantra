"""Runway Video Provider Package.

Supports Runway Gen-2, Gen-3 Alpha, Gen-3 Alpha Turbo video generation.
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
from app.modules.ai.adapters.protocols import RunwayVideoProtocol
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)

PROVIDER_NAME = "runway"


@dataclass
class RunwayProviderOptions:
    """Runway-specific provider options."""

    interpolate: bool = False
    upscale: bool = False
    watermark: bool = True
    camera_control: Optional[dict] = None
    motion_bucket_id: Optional[int] = None
    style: Optional[str] = None


class RunwayProvider:
    """Configured Runway video provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        self._protocol = RunwayVideoProtocol(
            base_url=settings.base_url or "https://api.runwayml.com/v1",
        )
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: RunwayProviderOptions | None = None) -> LanguageModel:
        """Create a Runway video model."""
        return self._factory.create_model(model_id, options)


def configure(
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: RunwayProviderOptions | None = None,
) -> RunwayProvider:
    """Configure a Runway video provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=base_url,
        default_options=default_options.__dict__ if default_options else {},
    )
    return RunwayProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> LanguageModel:
    """Create a Runway video model directly."""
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

    if settings.RUNWAY_API_KEY:
        _default_provider = configure(
            api_key=settings.RUNWAY_API_KEY,
            get_client=_default_get_client,
        )
    else:
        _default_provider = None
except Exception:
    _default_provider = None

provider = _default_provider