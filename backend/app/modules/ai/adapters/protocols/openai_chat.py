"""OpenAI Chat Completions protocol implementation."""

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


class OpenAIChatOptions(ProtocolOptions):
    """OpenAI-specific options."""

    # OpenAI chat doesn't have many extra options beyond base
    pass


class OpenAIChatProtocol(OpenAICompatibleProtocolBase):
    """OpenAI Chat Completions API protocol."""

    DEFAULT_BASE_URL = "https://api.openai.com/v1"
    PROTOCOL_NAME = "openai-chat"

    def build_auth_headers(self, api_key: str | None, organization: str | None = None, project: str | None = None, **extra: str) -> dict[str, str]:
        headers = super().build_auth_headers(api_key, **extra)
        if organization:
            headers["OpenAI-Organization"] = organization
        if project:
            headers["OpenAI-Project"] = project
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: Any,
        options: OpenAIChatOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        return super().prepare_request(model, messages, config, options, auth_headers)

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: Any,
        options: OpenAIChatOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        return super().prepare_stream_request(model, messages, config, options, auth_headers)

    def parse_response(self, data: dict[str, Any]) -> Any:
        return super().parse_response(data)

    def parse_stream_chunk(self, line: str) -> StreamChunk | None:
        return super().parse_stream_chunk(line)