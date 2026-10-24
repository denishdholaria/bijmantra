"""Cloudflare Workers AI Provider Package.

Supports Cloudflare Workers AI - edge inference platform.
Uses OpenAI-compatible API with account-specific endpoints.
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

PROVIDER_NAME = "cloudflare_workers_ai"


@dataclass
class CloudflareWorkersAIProviderOptions:
    """Cloudflare Workers AI-specific provider options."""

    # Cloudflare-specific parameters
    account_id: Optional[str] = None  # Required for endpoint construction
    gateway_id: Optional[str] = None  # Optional AI Gateway ID


class CloudflareWorkersAIProvider:
    """Configured Cloudflare Workers AI provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        account_id = settings.default_options.get("account_id")
        if not account_id:
            raise ValueError("Cloudflare Workers AI requires account_id")

        base_url = f"https://api.cloudflare.com/client/v4/accounts/{account_id}/ai/v1"
        
        self._protocol = OpenAICompatibleProtocol(
            base_url=base_url,
            provider_name=PROVIDER_NAME,
            default_headers={
                "Cf-Access-Client-Id": settings.default_options.get("client_id", ""),
                "Cf-Access-Client-Secret": settings.default_options.get("client_secret", ""),
            } if settings.default_options.get("client_id") else {},
        )
        self._factory = ProtocolModelFactory(
            protocol=self._protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def model(self, model_id: str, options: CloudflareWorkersAIProviderOptions | None = None) -> LanguageModel:
        """Create a Cloudflare Workers AI model."""
        return self._factory.create_model(model_id, options)


def configure(
    *,
    api_key: Optional[str] = None,
    account_id: str,
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: CloudflareWorkersAIProviderOptions | None = None,
) -> CloudflareWorkersAIProvider:
    """Configure a Cloudflare Workers AI provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=None,  # Built dynamically
        default_options={
            "account_id": account_id,
            **(default_options.__dict__ if default_options else {}),
        },
    )
    return CloudflareWorkersAIProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: Optional[str] = None,
    account_id: str,
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> LanguageModel:
    """Create a Cloudflare Workers AI model directly."""
    provider = configure(
        api_key=api_key,
        account_id=account_id,
        get_client=get_client,
    )
    return provider.model(model_id)


# Default provider instance
def _default_get_client() -> Awaitable[Any]:
    from app.core.http_client import get_async_client
    return get_async_client()


try:
    from app.core.config import settings

    if settings.CLOUDFLARE_API_KEY and settings.CLOUDFLARE_ACCOUNT_ID:
        _default_provider = configure(
            api_key=settings.CLOUDFLARE_API_KEY,
            account_id=settings.CLOUDFLARE_ACCOUNT_ID,
            get_client=_default_get_client,
        )
    else:
        _default_provider = None
except Exception:
    _default_provider = None

provider = _default_provider