"""Base protocol classes for AI provider HTTP APIs."""

from __future__ import annotations

import abc
import json
import logging
from collections.abc import AsyncGenerator
from dataclasses import dataclass
from typing import Any, Generic, TypeVar

logger = logging.getLogger(__name__)

# Avoid circular imports - import at runtime
LLMCallResult = Any
LLMConfig = Any

T = TypeVar("T", bound="ProtocolOptions")


@dataclass
class ProtocolOptions:
    """Base options for protocol requests."""

    max_tokens: int = 4096
    temperature: float = 0.7


@dataclass
class PreparedRequest:
    """Prepared HTTP request for a protocol call."""

    method: str
    url: str
    headers: dict[str, str]
    body: dict[str, Any] | None = None


@dataclass
class StreamChunk:
    """A chunk from a streaming response."""

    content: str | None = None
    is_final: bool = False
    usage: dict[str, int] | None = None
    model: str | None = None
    finish_reason: str | None = None
    error: str | None = None


class Protocol(abc.ABC, Generic[T]):
    """Base protocol for an AI provider HTTP API."""

    DEFAULT_BASE_URL: str
    PROTOCOL_NAME: str

    def __init__(self, base_url: str | None = None) -> None:
        self.base_url = base_url or self.DEFAULT_BASE_URL

    @abc.abstractmethod
    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: T,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        """Prepare a non-streaming request."""

    @abc.abstractmethod
    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: T,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        """Prepare a streaming request."""

    @abc.abstractmethod
    def parse_response(self, data: dict[str, Any]) -> LLMCallResult:
        """Parse a non-streaming response."""

    @abc.abstractmethod
    def parse_stream_chunk(self, line: str) -> StreamChunk | None:
        """Parse a single line from a streaming response. Returns None if line should be skipped."""

    def build_auth_headers(self, api_key: str | None, **extra: str) -> dict[str, str]:
        """Build authentication headers. Override in subclasses."""
        headers = {}
        if api_key:
            headers["Authorization"] = f"Bearer {api_key}"
        headers.update(extra)
        return headers


class OpenAICompatibleProtocolBase(Protocol[ProtocolOptions]):
    """Base class for OpenAI-compatible chat/completions APIs."""

    PROTOCOL_NAME = "openai-compatible"

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: ProtocolOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        body = {
            "model": model,
            "messages": messages,
            "max_tokens": options.max_tokens,
            "temperature": options.temperature,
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
        config: LLMConfig,
        options: ProtocolOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        body = {
            "model": model,
            "messages": messages,
            "max_tokens": options.max_tokens,
            "temperature": options.temperature,
            "stream": True,
        }
        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/chat/completions",
            headers={**auth_headers, "Content-Type": "application/json"},
            body=body,
        )

    def parse_response(self, data: dict[str, Any]) -> LLMCallResult:
        from app.modules.ai.services.provider_types import LLMCallResult as _LLMCallResult
        usage = data.get("usage", {})
        return _LLMCallResult(
            content=data["choices"][0]["message"]["content"].strip(),
            model_from_response=data.get("model"),
            tokens_used=usage.get("total_tokens"),
            input_tokens=usage.get("prompt_tokens"),
            output_tokens=usage.get("completion_tokens"),
        )

    def parse_stream_chunk(self, line: str) -> StreamChunk | None:
        if not line.startswith("data: "):
            return None
        data_str = line[6:]
        if data_str == "[DONE]":
            return StreamChunk(is_final=True)
        try:
            data = json.loads(data_str)
            delta = data.get("choices", [{}])[0].get("delta", {})
            if "content" in delta:
                return StreamChunk(content=delta["content"])
            if data.get("choices", [{}])[0].get("finish_reason"):
                return StreamChunk(
                    is_final=True,
                    finish_reason=data["choices"][0]["finish_reason"],
                    usage=data.get("usage"),
                    model=data.get("model"),
                )
        except json.JSONDecodeError:
            pass
        return None