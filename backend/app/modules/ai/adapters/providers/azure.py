"""Azure OpenAI Provider Package.

Supports Azure-hosted OpenAI models with API version management.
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
from app.modules.ai.adapters.protocols import OpenAIChatProtocol, OpenAIResponsesProtocol
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig, LLMProvider

logger = logging.getLogger(__name__)

PROVIDER_NAME = "azure"


@dataclass
class AzureProviderOptions:
    """Azure-specific provider options."""

    api_version: str = "2024-08-01-preview"
    reasoning_effort: Optional[str] = None
    text_verbosity: Optional[str] = None
    store: bool = True


class AzureProvider:
    """Configured Azure OpenAI provider."""

    def __init__(
        self,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.settings = settings
        self.get_client = get_client

        base_url = settings.base_url or "https://{resource}.openai.azure.com"
        self._resource_name = settings.default_options.get("resource_name", "")

        self._chat_protocol = OpenAIChatProtocol(base_url=base_url)
        self._responses_protocol = OpenAIResponsesProtocol(base_url=base_url)

        self._chat_factory = ProtocolModelFactory(
            protocol=self._chat_protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )
        self._responses_factory = ProtocolModelFactory(
            protocol=self._responses_protocol,
            provider_name=PROVIDER_NAME,
            settings=settings,
            get_client=get_client,
        )

    def _build_url(self, path: str) -> str:
        """Build URL with resource name and API version."""
        api_version = self.settings.default_options.get("api_version", "2024-08-01-preview")
        base = self.settings.base_url or f"https://{self._resource_name}.openai.azure.com"
        return f"{base}{path}?api-version={api_version}"

    def chat(self, model_id: str, options: AzureProviderOptions | None = None) -> LanguageModel:
        """Create a chat completions model."""
        model = self._chat_factory.create_model(model_id, options)
        # Override URL building for Azure
        original_prepare = model.factory.protocol.prepare_request

        def prepare_with_azure_url(model: str, messages: list, config: Any, opts: Any, auth: dict):
            request = original_prepare(model, messages, config, opts, auth)
            request.url = self._build_url(f"/openai/deployments/{model}/chat/completions")
            return request

        model.factory.protocol.prepare_request = prepare_with_azure_url
        return model

    def responses(self, model_id: str, options: AzureProviderOptions | None = None) -> LanguageModel:
        """Create a responses API model."""
        model = self._responses_factory.create_model(model_id, options)
        original_prepare = model.factory.protocol.prepare_request

        def prepare_with_azure_url(model: str, messages: list, config: Any, opts: Any, auth: dict):
            request = original_prepare(model, messages, config, opts, auth)
            request.url = self._build_url(f"/openai/deployments/{model}/responses")
            return request

        model.factory.protocol.prepare_request = prepare_with_azure_url
        return model

    def model(self, model_id: str, options: AzureProviderOptions | None = None) -> LanguageModel:
        """Default to responses API for newer models."""
        if any(m in model_id.lower() for m in ["gpt-4o", "gpt-5", "o1", "o3"]):
            return self.responses(model_id, options)
        return self.chat(model_id, options)


def configure(
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    resource_name: Optional[str] = None,
    api_version: str = "2024-08-01-preview",
    get_client: Callable[[], Awaitable[Any]] | None = None,
    default_options: AzureProviderOptions | None = None,
) -> AzureProvider:
    """Configure an Azure OpenAI provider."""
    settings = ProviderSettings(
        api_key=api_key,
        base_url=base_url,
        default_options={
            "resource_name": resource_name,
            "api_version": api_version,
            **(default_options.__dict__ if default_options else {}),
        },
    )
    return AzureProvider(settings, get_client)


def model(
    model_id: str,
    *,
    api_key: Optional[str] = None,
    base_url: Optional[str] = None,
    resource_name: Optional[str] = None,
    api_version: str = "2024-08-01-preview",
    get_client: Callable[[], Awaitable[Any]] | None = None,
) -> LanguageModel:
    """Create an Azure model directly."""
    provider = configure(
        api_key=api_key,
        base_url=base_url,
        resource_name=resource_name,
        api_version=api_version,
        get_client=get_client,
    )
    return provider.model(model_id)


# Default provider instance
def _default_get_client() -> Awaitable[Any]:
    from app.core.http_client import get_async_client
    return get_async_client()


try:
    from app.core.config import settings

    if settings.AZURE_OPENAI_API_KEY and settings.AZURE_OPENAI_RESOURCE:
        _default_provider = configure(
            api_key=settings.AZURE_OPENAI_API_KEY,
            resource_name=settings.AZURE_OPENAI_RESOURCE,
            api_version=getattr(settings, "AZURE_OPENAI_API_VERSION", "2024-08-01-preview"),
            get_client=_default_get_client,
        )
    else:
        _default_provider = None
except Exception:
    _default_provider = None

provider = _default_provider