"""Cohere Chat Protocol.

Ported from OpenCode's protocols/cohere-chat.ts.
Supports Cohere's chat API (Command, Command-R, Command-R+).
"""

from __future__ import annotations

import json
import logging
from dataclasses import dataclass, field
from typing import Any, Optional

from app.modules.ai.adapters.protocols.base import (
    PreparedRequest,
    Protocol,
    ProtocolOptions,
    StreamChunk,
)
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig

logger = logging.getLogger(__name__)


@dataclass
class CohereChatOptions(ProtocolOptions):
    """Cohere-specific options."""

    preamble: Optional[str] = None
    connectors: Optional[list[dict]] = None
    search_queries_only: bool = False
    documents: Optional[list[dict]] = None
    citation_quality: Optional[str] = None  # "accurate", "fast"
    temperature: Optional[float] = None
    top_p: Optional[float] = None
    top_k: Optional[int] = None
    frequency_penalty: Optional[float] = None
    presence_penalty: Optional[float] = None
    stop_sequences: Optional[list[str]] = None
    seed: Optional[int] = None
    citation_quality: Optional[str] = None  # "accurate", "fast"
    temperature: Optional[float] = None
    top_p: Optional[float] = None
    top_k: Optional[int] = None
    frequency_penalty: Optional[float] = None
    presence_penalty: Optional[float] = None
    stop_sequences: Optional[list[str]] = None
    seed: Optional[int] = None


class CohereChatProtocol(Protocol[CohereChatOptions]):
    """Cohere Chat API protocol."""

    DEFAULT_BASE_URL = "https://api.cohere.ai/v1"
    PROTOCOL_NAME = "cohere-chat"

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        headers = {"Content-Type": "application/json"}
        if api_key:
            headers["Authorization"] = f"Bearer {api_key}"
        headers.update(extra)
        return headers

    def _convert_messages(self, messages: list[dict[str, str]]) -> tuple[list[dict], Optional[str]]:
        """Convert messages to Cohere format (chat_history + message)."""
        chat_history = []
        message = ""
        preamble = None

        for msg in messages:
            if msg["role"] == "system":
                preamble = msg["content"]
            elif msg["role"] == "user":
                if message:
                    chat_history.append({"role": "USER", "message": message})
                message = msg["content"]
            elif msg["role"] == "assistant":
                if message:
                    chat_history.append({"role": "USER", "message": message})
                chat_history.append({"role": "CHATBOT", "message": msg["content"]})
                message = ""

        return chat_history, preamble

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: CohereChatOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        chat_history, preamble = self._convert_messages(messages)

        body: dict[str, Any] = {
            "model": model,
            "message": messages[-1]["content"] if messages else "",
            "chat_history": chat_history,
            "max_tokens": options.max_tokens,
        }

        if preamble:
            body["preamble"] = preamble

        if options.temperature is not None:
            body["temperature"] = options.temperature
        if options.top_p is not None:
            body["p"] = options.top_p
        if options.top_k is not None:
            body["k"] = options.top_k
        if options.frequency_penalty is not None:
            body["frequency_penalty"] = options.frequency_penalty
        if options.presence_penalty is not None:
            body["presence_penalty"] = options.presence_penalty
        if options.stop_sequences:
            body["stop_sequences"] = options.stop_sequences
        if options.seed is not None:
            body["seed"] = options.seed
        if options.connectors:
            body["connectors"] = options.connectors
        if options.search_queries_only:
            body["search_queries_only"] = options.search_queries_only
        if options.documents:
            body["documents"] = options.documents
        if options.citation_quality:
            body["citation_quality"] = options.citation_quality

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/chat",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: CohereChatOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        request = self.prepare_request(model, messages, config, options, auth_headers)
        request.body["stream"] = True
        return request

    def parse_response(self, data: dict[str, Any]) -> LLMCallResult:
        text = data.get("text", "")
        usage = data.get("meta", {}).get("tokens", {})
        return LLMCallResult(
            content=text.strip(),
            model_from_response=data.get("model"),
            tokens_used=(usage.get("input_tokens", 0) + usage.get("output_tokens", 0)) or None,
            input_tokens=usage.get("input_tokens"),
            output_tokens=usage.get("output_tokens"),
        )

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        if not line.startswith("data: "):
            return None
        data_str = line[6:]
        if data_str == "[DONE]":
            return StreamChunk(is_final=True)
        try:
            data = json.loads(data_str)

            event_type = data.get("event_type")

            if event_type == "text-generation":
                return StreamChunk(content=data.get("text", ""))

            if event_type == "stream-end":
                usage = data.get("response", {}).get("meta", {}).get("tokens", {})
                return StreamChunk(
                    is_final=True,
                    usage={
                        "total_tokens": usage.get("input_tokens", 0) + usage.get("output_tokens", 0),
                        "input_tokens": usage.get("input_tokens"),
                        "output_tokens": usage.get("output_tokens"),
                    },
                )

            if event_type == "error":
                return StreamChunk(
                    error=data.get("message", "Unknown error"),
                    is_final=True,
                )

        except json.JSONDecodeError:
            pass
        return None


def create_cohere_protocol() -> CohereChatProtocol:
    """Create Cohere Chat protocol."""
    return CohereChatProtocol()


__all__ = ["CohereChatProtocol", "CohereChatOptions", "create_cohere_protocol"]