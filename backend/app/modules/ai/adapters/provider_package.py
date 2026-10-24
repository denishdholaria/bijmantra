"""Provider package abstraction - configuration, factories, and model creation.

This follows the OpenCode pattern where each provider exports:
- configure(): Factory to create a configured provider
- model(): Create a language model for the provider
- provider: Default configured instance
"""

from __future__ import annotations

import logging
from abc import ABC, abstractmethod
from collections.abc import AsyncGenerator, Awaitable, Callable
from dataclasses import dataclass, field
from typing import Any, Generic, TypeVar

logger = logging.getLogger(__name__)

# Avoid circular imports
LLMCallResult = Any
LLMConfig = Any
LLMProvider = Any

T = TypeVar("T")


@dataclass
class ProviderSettings:
    """Settings for a provider instance."""

    api_key: str | None = None
    base_url: str | None = None
    organization: str | None = None
    project: str | None = None
    default_headers: dict[str, str] = field(default_factory=dict)
    default_options: dict[str, Any] = field(default_factory=dict)
    available: bool = True


class ModelFactory(ABC, Generic[T]):
    """Factory for creating model instances with a specific protocol."""

    def __init__(
        self,
        protocol: Any,
        provider_name: str,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        self.protocol = protocol
        self.provider_name = provider_name
        self.settings = settings
        self.get_client = get_client

    @abstractmethod
    def create_model(self, model_id: str, options: T | None = None) -> "LanguageModel[T]":
        """Create a language model instance."""

    def _build_auth_headers(self) -> dict[str, str]:
        return self.protocol.build_auth_headers(
            self.settings.api_key,
            **self.settings.default_headers,
        )


class LanguageModel(ABC, Generic[T]):
    """A language model instance for a specific provider and model ID."""

    def __init__(
        self,
        model_id: str,
        factory: ModelFactory[T],
        options: T | None = None,
    ) -> None:
        self.model_id = model_id
        self.factory = factory
        self.options = options

    @abstractmethod
    async def generate(
        self,
        messages: list[dict[str, str]],
        config: LLMConfig | None = None,
    ) -> LLMCallResult | None:
        """Generate a non-streaming completion."""

    @abstractmethod
    async def stream(
        self,
        messages: list[dict[str, str]],
        config: LLMConfig | None = None,
    ) -> AsyncGenerator[str]:
        """Generate a streaming completion."""

    def _merge_config(self, config: LLMConfig | None) -> LLMConfig:
        """Merge model config with request config."""
        if config is None:
            # Import here to avoid circular deps
            from app.modules.ai.services.provider_types import LLMConfig as _LLMConfig, LLMProvider as _LLMProvider
            config = _LLMConfig(
                provider=_LLMProvider(self.provider_name),
                model=self.model_id,
                api_key=self.factory.settings.api_key,
                base_url=self.factory.settings.base_url or self.factory.protocol.base_url,
            )
        else:
            # Override with factory settings if not set in config
            if config.api_key is None:
                config.api_key = self.factory.settings.api_key
            if config.base_url is None and self.factory.settings.base_url:
                config.base_url = self.factory.settings.base_url
        return config


class ProtocolModelFactory(ModelFactory[T]):
    """Model factory using a protocol."""

    def __init__(
        self,
        protocol: Any,
        provider_name: str,
        settings: ProviderSettings,
        get_client: Callable[[], Awaitable[Any]],
    ) -> None:
        super().__init__(protocol, provider_name, settings, get_client)

    def create_model(self, model_id: str, options: T | None = None) -> "ProtocolLanguageModel[T]":
        return ProtocolLanguageModel(model_id, self, options)


class ProtocolLanguageModel(LanguageModel[T]):
    """Language model using a protocol for HTTP communication."""

    async def generate(
        self,
        messages: list[dict[str, str]],
        config: LLMConfig | None = None,
    ) -> LLMCallResult | None:
        config = self._merge_config(config)
        client = await self.factory.get_client()

        request = self.factory.protocol.prepare_request(
            model=self.model_id,
            messages=messages,
            config=config,
            options=self.options,
            auth_headers=self.factory._build_auth_headers(),
        )

        try:
            response = await client.request(request.method, request.url, headers=request.headers, json=request.body)
            if response.status_code == 200:
                data = response.json()
                return self.factory.protocol.parse_response(data)
            else:
                error_text = response.text
                logger.error("[%s] API error %s: %s", self.provider_name, response.status_code, error_text)
                return None
        except Exception as e:
            logger.error("[%s] Request error: %s", self.provider_name, e)
            raise

    async def stream(
        self,
        messages: list[dict[str, str]],
        config: LLMConfig | None = None,
    ) -> AsyncGenerator[str]:
        config = self._merge_config(config)
        client = await self.factory.get_client()

        request = self.factory.protocol.prepare_stream_request(
            model=self.model_id,
            messages=messages,
            config=config,
            options=self.options,
            auth_headers=self.factory._build_auth_headers(),
        )

        try:
            async with client.stream(request.method, request.url, headers=request.headers, json=request.body) as response:
                if response.status_code != 200:
                    error_text = await response.aread()
                    logger.error("[%s] Stream error %s: %s", self.provider_name, response.status_code, error_text)
                    yield f"[API Error {response.status_code}]"
                    return

                async for line in response.aiter_lines():
                    chunk = self.factory.protocol.parse_stream_chunk(line)
                    if chunk is None:
                        continue
                    if chunk.error:
                        logger.error("[%s] Stream error: %s", self.provider_name, chunk.error)
                        yield f"[Error: {chunk.error}]"
                        return
                    if chunk.content:
                        yield chunk.content
                    if chunk.is_final:
                        break
        except Exception as e:
            logger.error("[%s] Streaming error: %s", self.provider_name, e)
            yield f"[Error: {str(e)}]"