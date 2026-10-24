"""OpenAI-Compatible Responses API Protocol.

For providers that implement the OpenAI Responses API format:
- Groq
- Together AI
- Fireworks
- DeepSeek
- OpenRouter
- etc.
"""

from __future__ import annotations

import json
import logging
from dataclasses import dataclass, field
from typing import Any, Optional

from app.modules.ai.adapters.protocols.openai_responses import OpenAIResponsesProtocol, OpenAIResponsesOptions
from app.modules.ai.adapters.protocols.base import PreparedRequest
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig

logger = logging.getLogger(__name__)


@dataclass
class OpenAICompatibleResponsesOptions(OpenAIResponsesOptions):
    """Options for OpenAI-compatible Responses API."""

    pass


class OpenAICompatibleResponsesProtocol(OpenAIResponsesProtocol):
    """OpenAI-compatible Responses API protocol."""

    PROTOCOL_NAME = "openai-compatible-responses"

    def __init__(
        self,
        base_url: str,
        provider_name: str,
        default_headers: dict[str, str] | None = None,
    ) -> None:
        super().__init__()
        self.base_url = base_url
        self.provider_name = provider_name
        self.default_headers = default_headers or {}

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        headers = super().build_auth_headers(api_key, **extra)
        headers.update(self.default_headers)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: Any,
        options: OpenAICompatibleResponsesOptions,
        auth_headers: dict[str, str],
    ) -> Any:
        # Use parent's prepare_request but with custom base_url
        request = super().prepare_request(model, messages, config, options, auth_headers)
        request.url = f"{self.base_url}/responses"
        return request

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: Any,
        options: OpenAICompatibleResponsesOptions,
        auth_headers: dict[str, str],
    ) -> Any:
        request = self.prepare_request(model, messages, config, options, auth_headers)
        request.body["stream"] = True
        return request


# Pre-configured protocols for common providers
def create_groq_responses_protocol() -> OpenAICompatibleResponsesProtocol:
    """Create Groq Responses API protocol."""
    return OpenAICompatibleResponsesProtocol(
        base_url="https://api.groq.com/openai/v1",
        provider_name="groq",
    )


def create_together_responses_protocol() -> OpenAICompatibleResponsesProtocol:
    """Create Together AI Responses API protocol."""
    return OpenAICompatibleResponsesProtocol(
        base_url="https://api.together.xyz/v1",
        provider_name="together",
    )


def create_fireworks_responses_protocol() -> OpenAICompatibleResponsesProtocol:
    """Create Fireworks Responses API protocol."""
    return OpenAICompatibleResponsesProtocol(
        base_url="https://api.fireworks.ai/inference/v1",
        provider_name="fireworks",
    )


def create_deepseek_responses_protocol() -> OpenAICompatibleResponsesProtocol:
    """Create DeepSeek Responses API protocol."""
    return OpenAICompatibleResponsesProtocol(
        base_url="https://api.deepseek.com/v1",
        provider_name="deepseek",
    )


def create_openrouter_responses_protocol() -> OpenAICompatibleResponsesProtocol:
    """Create OpenRouter Responses API protocol."""
    return OpenAICompatibleResponsesProtocol(
        base_url="https://openrouter.ai/api/v1",
        provider_name="openrouter",
        default_headers={
            "HTTP-Referer": "https://bijmantra.org",
            "X-Title": "BijMantra REEVU",
        },
    )


__all__ = [
    "OpenAICompatibleResponsesOptions",
    "OpenAICompatibleResponsesProtocol",
    "create_groq_responses_protocol",
    "create_together_responses_protocol",
    "create_fireworks_responses_protocol",
    "create_deepseek_responses_protocol",
    "create_openrouter_responses_protocol",
]