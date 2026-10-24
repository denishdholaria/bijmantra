"""AWS Bedrock Event Stream Protocol.

Ported from OpenCode's protocols/bedrock-event-stream.ts.
Handles streaming responses from Bedrock Converse API.
"""

from __future__ import annotations

import json
import logging
from typing import Any, Optional

from app.modules.ai.adapters.protocols.base import (
    PreparedRequest,
    Protocol,
    ProtocolOptions,
    StreamChunk,
)
from app.modules.ai.services.provider_types import LLMCallResult, LLMConfig

logger = logging.getLogger(__name__)


class BedrockEventStreamOptions(ProtocolOptions):
    """Bedrock event stream options."""

    pass


class BedrockEventStreamProtocol(Protocol[BedrockEventStreamOptions]):
    """AWS Bedrock Event Stream protocol for streaming."""

    PROTOCOL_NAME = "bedrock-event-stream"

    def __init__(self, region: str = "us-east-1") -> None:
        super().__init__(f"https://bedrock-runtime.{region}.amazonaws.com")

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        # Bedrock uses AWS SigV4 auth - actual signing done by transport
        headers = {"Content-Type": "application/json"}
        headers.update(extra)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: BedrockEventStreamOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        # This is used for the streaming endpoint
        return self.prepare_stream_request(model, messages, config, options, auth_headers)

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: BedrockEventStreamOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        # Convert messages to Bedrock format
        bedrock_messages = []
        system = None

        for msg in messages:
            if msg["role"] == "system":
                system = msg["content"]
            else:
                role = "user" if msg["role"] == "user" else "assistant"
                bedrock_messages.append({
                    "role": role,
                    "content": [{"text": msg["content"]}],
                })

        body: dict[str, Any] = {
            "modelId": model,
            "messages": bedrock_messages,
            "inferenceConfig": {
                "maxTokens": options.max_tokens,
                "temperature": options.temperature,
            },
        }

        if system:
            body["system"] = [{"text": system}]

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/model/{model}/converse-stream",
            headers=auth_headers,
            body=body,
        )

    def parse_response(self, data: dict[str, Any]) -> Any:
        # Not used for streaming
        return LLMCallResult(
            content="",
            model_from_response=data.get("modelId"),
        )

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        """Parse Bedrock event stream chunk."""
        line = line.strip()
        if not line:
            return None

        try:
            # Bedrock event stream uses JSON lines
            data = json.loads(line)

            # Handle different event types
            if "contentBlockDelta" in data:
                delta = data["contentBlockDelta"].get("delta", {})
                if "text" in delta:
                    return StreamChunk(content=delta["text"])

            if "contentBlockStop" in data:
                return StreamChunk(is_final=True)

            if "metadata" in data:
                metadata = data["metadata"]
                usage = metadata.get("usage", {})
                return StreamChunk(
                    is_final=True,
                    usage={
                        "total_tokens": usage.get("totalTokens"),
                        "input_tokens": usage.get("inputTokens"),
                        "output_tokens": usage.get("outputTokens"),
                    },
                    model=metadata.get("modelId"),
                )

            if "amazon-bedrock-trace" in data:
                # Trace events - ignore for now
                pass

            if "contentBlockStart" in data:
                # Content block started
                pass

            if "messageStart" in data:
                # Message started
                pass

            if "messageStop" in data:
                # Message stopped
                return StreamChunk(is_final=True)

        except json.JSONDecodeError:
            logger.debug(f"Failed to parse Bedrock event: {line[:100]}")

        return None


__all__ = ["BedrockEventStreamProtocol", "BedrockEventStreamOptions"]