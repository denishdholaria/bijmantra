"""Vercel AI Gateway Provider Package.

Supports Vercel AI Gateway - unified API for multiple LLM providers.
Uses OpenAI-compatible API with gateway-specific routing.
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

PROVIDER_NAME = "vercel_ai_gateway"


@dataclass
class VercelAIGatewayProviderOptions:
    """Vercel AI Gateway-specific provider options."""

    # Vercel AI Gateway-specific parameters
    gateway_id: Optional[str] = None  # Gateway ID for routing
    custom_headers: Optional[dict[str, str]] = None


class VercelAIGatewayProvider:
    """Configured Vercel AI Gateway provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        gateway_id = settings.default_options.get("gateway_id")
        if not gateway_id:
            raise ValueError("Vercel AI Gateway requires gateway_id")

        base_url = f"https://gateway.ai.cloudflare.com/v1/{gateway_id}"
        
        self._protocol = OpenAICompatibleProtocol(
            base_url=base_url,
            provider_name=PROVIDER_NAME,
            default_headers={
                "Authorization": f"Bearer {settings.api_key}",
            } if settings.api_key else {},
        )
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: CloudflareWorkersAIProviderOptions | None = None) -> LanguageModel:
        """Create a Vercel AI Gateway model."""
        return self._factory.create_model(model_id, options)


def configure(
    *,
    api_key: Optional[str] = None,
    gateway_id: str,
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: Optional[Any] = None,
) -> 'VercelAIGatewayProvider':
    """Configure a Vercel AI Gateway provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=None,  # Built dynamically
        default_options={
            "gateway_id": gateway_id,
            **(default_options.__dict__ if default_options else {}),
        },
    )
    return VercelAIGatewayProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: Optional[str] = None,
    gateway_id: str,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> 'LanguageModel':
    """Create a Vercel AI Gateway model directly."""
    provider = configure(
        api_key=api_key,
        gateway_id=gateway_id,
        get_client=get_client,
    )
    return provider.model(model_id)


# Default provider instance
def _default_get_client() -> Awaitable[Any]:
    from app.core.http_client import get_async_client
    return get_async_client()


try:
    from app.core.config import settings

    if settings.VERCEL_AI_GATEWAY_ID:
        _default_provider = configure(
            gateway_id=settings.VERCEL_AI_GATEWAY_ID,
            api_key=settings.VERCEL_AI_GATEWAY_API_KEY,
            get_client=_default_get_client,
        )
    else:
        _default_provider = None
except Exception:
    _default_provider = None

provider = _default_provider