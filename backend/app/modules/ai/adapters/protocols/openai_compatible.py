"""OpenAI-compatible protocol for providers like Groq, TogetherAI, OpenRouter, etc."""

from __future__ import annotations

import logging
from typing import Any

from app.modules.ai.adapters.protocols.base import (
    OpenAICompatibleProtocolBase,
    PreparedRequest,
    ProtocolOptions,
    StreamChunk,
)

logger = logging.getLogger(__name__)


class OpenAICompatibleOptions(ProtocolOptions):
    """Options for OpenAI-compatible APIs."""

    # Most OpenAI-compatible APIs support the same options
    pass


class OpenAICompatibleProtocol(OpenAICompatibleProtocolBase):
    """Generic OpenAI-compatible chat/completions protocol."""

    PROTOCOL_NAME = "openai-compatible"

    def __init__(
        self,
        base_url: str,
        provider_name: str,
        default_headers: dict[str, str] | None = None,
        extra_body_fields: dict[str, Any] | None = None,
    ) -> None:
        super().__init__(base_url)
        self.provider_name = provider_name
        self.default_headers = default_headers or {}
        self.extra_body_fields = extra_body_fields or {}

    def build_auth_headers(self, api_key: str | None, **extra: str) -> dict[str, str]:
        headers = super().build_auth_headers(api_key, **extra)
        headers.update(self.default_headers)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: Any,
        options: OpenAICompatibleOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        body = {
            "model": model,
            "messages": messages,
            "max_tokens": options.max_tokens,
            "temperature": options.temperature,
            **self.extra_body_fields,
        }
        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/chat/completions",
            headers={**auth_headers, "Content-Type": "application/json"},
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: Any,
        options: OpenAICompatibleOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        body = {
            "model": model,
            "messages": messages,
            "max_tokens": options.max_tokens,
            "temperature": options.temperature,
            "stream": True,
            **self.extra_body_fields,
        }
        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/chat/completions",
            headers={**auth_headers, "Content-Type": "application/json"},
            body=body,
        )


# Pre-configured protocols for common providers
def create_groq_protocol() -> OpenAICompatibleProtocol:
    """Create a Groq-specific protocol."""
    return OpenAICompatibleProtocol(
        base_url="https://api.groq.com/openai/v1",
        provider_name="groq",
    )


def create_together_protocol() -> OpenAICompatibleProtocol:
    """Create a TogetherAI-specific protocol."""
    return OpenAICompatibleProtocol(
        base_url="https://api.together.xyz/v1",
        provider_name="together",
    )


def create_openrouter_protocol() -> OpenAICompatibleProtocol:
    """Create an OpenRouter-specific protocol."""
    return OpenAICompatibleProtocol(
        base_url="https://openrouter.ai/api/v1",
        provider_name="openrouter",
        default_headers={
            "HTTP-Referer": "https://bijmantra.org",
            "X-Title": "BijMantra REEVU",
        },
    )


def create_fireworks_protocol() -> OpenAICompatibleProtocol:
    """Create a Fireworks-specific protocol."""
    return OpenAICompatibleProtocol(
        base_url="https://api.fireworks.ai/inference/v1",
        provider_name="fireworks",
    )


def create_deepseek_protocol() -> OpenAICompatibleProtocol:
    """Create a DeepSeek-specific protocol."""
    return OpenAICompatibleProtocol(
        base_url="https://api.deepseek.com/v1",
        provider_name="deepseek",
    )


def create_nvidia_nim_protocol(base_url: str) -> OpenAICompatibleProtocol:
    """Create an NVIDIA NIM-specific protocol."""
    return OpenAICompatibleProtocol(
        base_url=base_url,
        provider_name="nvidia_nim",
    )


def create_opencode_zen_protocol() -> OpenAICompatibleProtocol:
    """Create an OpenCode Zen-specific protocol."""
    return OpenAICompatibleProtocol(
        base_url="https://opencode.ai/zen/v1",
        provider_name="opencode_zen",
        default_headers={
            "User-Agent": "bijmantra-reevu/zen",
        },
    )