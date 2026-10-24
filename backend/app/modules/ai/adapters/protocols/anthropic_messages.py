"""Anthropic Messages protocol implementation."""

from __future__ import annotations

import json
import logging
from typing import Any

from app.modules.ai.adapters.protocols.base import (
    PreparedRequest,
    Protocol,
    ProtocolOptions,
    StreamChunk,
)

logger = logging.getLogger(__name__)


class AnthropicMessagesOptions(ProtocolOptions):
    """Anthropic-specific options."""

    thinking_budget: int | None = None
    stop_sequences: list[str] | None = None


class AnthropicMessagesProtocol(Protocol[AnthropicMessagesOptions]):
    """Anthropic Messages API protocol."""

    DEFAULT_BASE_URL = "https://api.anthropic.com/v1"
    PROTOCOL_NAME = "anthropic-messages"

    def build_auth_headers(self, api_key: str | None, **extra: str) -> dict[str, str]:
        headers = {"anthropic-version": "2023-06-01", "Content-Type": "application/json"}
        if api_key:
            headers["x-api-key"] = api_key
        headers.update(extra)
        return headers

    def _split_messages(self, messages: list[dict[str, str]]) -> tuple[str | None, list[dict[str, str]]]:
        """Split messages into system prompt and chat messages."""
        system = None
        chat_messages = []
        for msg in messages:
            if msg["role"] == "system":
                system = msg["content"]
            else:
                chat_messages.append(msg)
        return system, chat_messages

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: Any,
        options: AnthropicMessagesOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        system, chat_messages = self._split_messages(messages)

        body: dict[str, Any] = {
            "model": model,
            "max_tokens": options.max_tokens,
            "messages": chat_messages,
        }
        if system:
            body["system"] = system
        if options.temperature != 0.7:
            body["temperature"] = options.temperature
        if options.thinking_budget:
            body["thinking"] = {"type": "enabled", "budget_tokens": options.thinking_budget}
        if options.stop_sequences:
            body["stop_sequences"] = options.stop_sequences

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/messages",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: Any,
        options: AnthropicMessagesOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        request = self.prepare_request(model, messages, config, options, auth_headers)
        request.body["stream"] = True
        return request

    def parse_response(self, data: dict[str, Any]) -> Any:
        from app.modules.ai.services.provider_types import LLMCallResult
        usage = data.get("usage", {})
        input_tokens = usage.get("input_tokens")
        output_tokens = usage.get("output_tokens")
        content_list = data.get("content", [])
        content = ""
        if content_list:
            content = content_list[0].get("text", "").strip()
        return LLMCallResult(
            content=content,
            model_from_response=data.get("model"),
            tokens_used=(input_tokens or 0) + (output_tokens or 0) if input_tokens or output_tokens else None,
            input_tokens=input_tokens,
            output_tokens=output_tokens,
        )

    def parse_stream_chunk(self, line: str) -> StreamChunk | None:
        if not line.startswith("data: "):
            return None
        data_str = line[6:]
        try:
            data = json.loads(data_str)
            if data.get("type") == "content_block_delta":
                delta = data.get("delta", {})
                if "text" in delta:
                    return StreamChunk(content=delta["text"])
            if data.get("type") == "message_stop":
                return StreamChunk(is_final=True)
            if data.get("type") == "error":
                return StreamChunk(error=data.get("error", {}).get("message", "Unknown error"), is_final=True)
        except json.JSONDecodeError:
            pass
        return None