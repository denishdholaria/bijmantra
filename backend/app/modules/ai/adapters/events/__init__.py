"""Unified LLM Event Streaming System.

Ported from OpenCode's LLMEvent system. Provides a single event type for all
streaming operations: text, reasoning, tool calls, completion, errors.

Event types:
- TextDelta / TextEnd — assistant text streaming
- ReasoningDelta / ReasoningEnd — hidden reasoning (o1, etc.)
- ToolInputStart / ToolInputDelta / ToolInputEnd — tool input streaming
- ToolCall / ToolResult / ToolError — tool execution
- StepStart / StepFinish — multi-step reasoning
- Finish — completion with finish reason details
- ProviderError — classified provider errors
"""

from __future__ import annotations

import uuid
from dataclasses import dataclass, field
from datetime import datetime
from functools import reduce
from enum import Enum
from typing import Any, Literal, Optional, Union

from app.modules.ai.services.provider_types import LLMProvider


class FinishReason(str, Enum):
    """Normalized finish reasons across providers."""

    STOP = "stop"
    LENGTH = "length"
    CONTENT_FILTER = "content_filter"
    TOOL_CALLS = "tool_calls"
    ERROR = "error"
    CANCELLED = "cancelled"
    UNKNOWN = "unknown"


@dataclass
class FinishReasonDetails:
    """Detailed finish reason with provider-specific info."""

    normalized: FinishReason
    raw: Optional[str] = None
    category: Optional[str] = None  # e.g., "cyber", "violence"
    explanation: Optional[str] = None


@dataclass
class Usage:
    """Token usage with inclusive totals and non-overlapping breakdown.

    Inclusive totals (match OpenAI/AI SDK convention):
    - input_tokens: total prompt tokens INCLUDING cached reads/writes
    - output_tokens: total output tokens INCLUDING reasoning
    - total_tokens: provider total or input + output

    Non-overlapping breakdown (independently meaningful):
    - non_cached_input_tokens: fresh prompt portion
    - cache_read_input_tokens: served from cache
    - cache_write_input_tokens: written to cache
    - reasoning_tokens: subset of output_tokens spent on reasoning

    Invariant: non_cached + cache_read + cache_write = input_tokens
    """

    # Inclusive totals
    context_tokens: Optional[int] = None
    input_tokens: Optional[int] = None
    output_tokens: Optional[int] = None
    total_tokens: Optional[int] = None

    # Non-overlapping breakdown
    non_cached_input_tokens: Optional[int] = None
    cache_read_input_tokens: Optional[int] = None
    cache_write_input_tokens: Optional[int] = None
    reasoning_tokens: Optional[int] = None

    # Provider raw usage for audit
    provider_metadata: Optional[dict[str, Any]] = None

    @property
    def visible_output_tokens(self) -> int:
        """Non-reasoning output tokens (output - reasoning, clamped to 0)."""
        return max(0, (self.output_tokens or 0) - (self.reasoning_tokens or 0))

    @classmethod
    def from_openai(cls, usage: dict[str, Any], provider: str = "openai") -> "Usage":
        """Parse OpenAI usage (includes cached tokens in input)."""
        prompt_tokens = usage.get("prompt_tokens", 0)
        completion_tokens = usage.get("completion_tokens", 0)
        total = usage.get("total_tokens", prompt_tokens + completion_tokens)

        # OpenAI reports cached tokens in prompt_tokens_details
        cached = usage.get("prompt_tokens_details", {})
        cache_read = cached.get("cached_tokens", 0)

        return cls(
            input_tokens=prompt_tokens,
            output_tokens=completion_tokens,
            total_tokens=total,
            non_cached_input_tokens=max(0, prompt_tokens - cache_read),
            cache_read_input_tokens=cache_read,
            cache_write_input_tokens=0,  # OpenAI doesn't report this
            reasoning_tokens=usage.get("completion_tokens_details", {}).get("reasoning_tokens"),
            provider_metadata={provider: usage},
        )

    @classmethod
    def from_anthropic(cls, usage: dict[str, Any], provider: str = "anthropic") -> "Usage":
        """Parse Anthropic usage (input_tokens is non-cached only)."""
        input_tokens = usage.get("input_tokens", 0)
        output_tokens = usage.get("output_tokens", 0)
        cache_read = usage.get("cache_read_input_tokens", 0)
        cache_write = usage.get("cache_creation_input_tokens", 0)

        return cls(
            input_tokens=input_tokens + cache_read + cache_write,
            output_tokens=output_tokens,
            total_tokens=input_tokens + cache_read + cache_write + output_tokens,
            non_cached_input_tokens=input_tokens,
            cache_read_input_tokens=cache_read,
            cache_write_input_tokens=cache_write,
            reasoning_tokens=usage.get("output_tokens_details", {}).get("thinking_tokens"),
            provider_metadata={provider: usage},
        )

    @classmethod
    def from_google(cls, usage: dict[str, Any], provider: str = "google") -> "Usage":
        """Parse Google usage."""
        return cls(
            input_tokens=usage.get("promptTokenCount"),
            output_tokens=usage.get("candidatesTokenCount"),
            total_tokens=usage.get("totalTokenCount"),
            provider_metadata={provider: usage},
        )


# ---------------------------------------------------------------------------
# Event Types
# ---------------------------------------------------------------------------

EventType = Literal[
    "text_start",
    "text_delta",
    "text_end",
    "reasoning_start",
    "reasoning_delta",
    "reasoning_end",
    "tool_input_start",
    "tool_input_delta",
    "tool_input_end",
    "tool_call",
    "tool_result",
    "tool_error",
    "step_start",
    "step_finish",
    "finish",
    "provider_error",
]


def _make_id() -> str:
    return uuid.uuid4().hex[:24]


@dataclass
class BaseEvent:
    """Base event with common fields."""

    type: EventType
    timestamp: datetime = field(default_factory=datetime.utcnow)
    provider_metadata: Optional[dict[str, Any]] = None


@dataclass
class TextStart(BaseEvent):
    type: Literal["text_start"] = "text_start"
    id: str = field(default_factory=_make_id)


@dataclass
class TextDelta(BaseEvent):
    type: Literal["text_delta"] = "text_delta"
    id: str = ""
    text: str = ""


@dataclass
class TextEnd(BaseEvent):
    type: Literal["text_end"] = "text_end"
    id: str = ""
    text: Optional[str] = None  # Authoritative complete value


@dataclass
class ReasoningStart(BaseEvent):
    type: Literal["reasoning_start"] = "reasoning_start"
    id: str = field(default_factory=_make_id)


@dataclass
class ReasoningDelta(BaseEvent):
    type: Literal["reasoning_delta"] = "reasoning_delta"
    id: str = ""
    text: str = ""


@dataclass
class ReasoningEnd(BaseEvent):
    type: Literal["reasoning_end"] = "reasoning_end"
    id: str = ""
    text: Optional[str] = None


@dataclass
class ToolInputStart(BaseEvent):
    type: Literal["tool_input_start"] = "tool_input_start"
    id: str = field(default_factory=_make_id)
    name: str = ""
    namespace: Optional[str] = None
    provider_executed: Optional[bool] = None
    provider_metadata: Optional[dict] = None


@dataclass
class ToolInputDelta(BaseEvent):
    type: Literal["tool_input_delta"] = "tool_input_delta"
    id: str = ""
    name: str = ""
    namespace: Optional[str] = None
    text: str = ""
    input: Optional[Any] = None  # Best-effort parse


@dataclass
class ToolInputEnd(BaseEvent):
    type: Literal["tool_input_end"] = "tool_input_end"
    id: str = ""
    name: str = ""
    namespace: Optional[str] = None
    provider_metadata: Optional[dict] = None


@dataclass
class ToolCall(BaseEvent):
    type: Literal["tool_call"] = "tool_call"
    id: str = ""
    name: str = ""
    namespace: Optional[str] = None
    input: Any = None
    provider_executed: Optional[bool] = None
    provider_metadata: Optional[dict] = None


@dataclass
class ToolResult(BaseEvent):
    type: Literal["tool_result"] = "tool_result"
    id: str = ""
    name: str = ""
    namespace: Optional[str] = None
    result: Any = None  # ToolResultValue (success/error)
    output: Optional[Any] = None  # Projected output for model
    provider_executed: Optional[bool] = None
    provider_metadata: Optional[dict] = None


@dataclass
class ToolError(BaseEvent):
    type: Literal["tool_error"] = "tool_error"
    id: str = ""
    name: str = ""
    namespace: Optional[str] = None
    message: str = ""
    error: Optional[Exception] = None
    provider_metadata: Optional[dict] = None


@dataclass
class StepStart(BaseEvent):
    type: Literal["step_start"] = "step_start"
    index: int = 0


@dataclass
class StepFinish(BaseEvent):
    type: Literal["step_finish"] = "step_finish"
    index: int = 0
    reason: FinishReasonDetails = field(default_factory=lambda: FinishReasonDetails(normalized=FinishReason.UNKNOWN))
    usage: Optional[Usage] = None


@dataclass
class Finish(BaseEvent):
    type: Literal["finish"] = "finish"
    reason: FinishReasonDetails = field(default_factory=lambda: FinishReasonDetails(normalized=FinishReason.UNKNOWN))
    usage: Optional[Usage] = None


@dataclass
class ProviderError(BaseEvent):
    type: Literal["provider_error"] = "provider_error"
    message: str = ""
    classification: Optional[str] = None  # "auth", "rate_limit", "context_overflow", etc.


# Union of all events
LLMEvent = Union[
    TextStart,
    TextDelta,
    TextEnd,
    ReasoningStart,
    ReasoningDelta,
    ReasoningEnd,
    ToolInputStart,
    ToolInputDelta,
    ToolInputEnd,
    ToolCall,
    ToolResult,
    ToolError,
    StepStart,
    StepFinish,
    Finish,
    ProviderError,
]


# ---------------------------------------------------------------------------
# Event Constructors (camelCase aliases)
# ---------------------------------------------------------------------------

class LLMEventFactory:
    """Factory for creating LLM events with proper IDs."""

    @staticmethod
    def text_start(id: Optional[str] = None, provider_metadata: Optional[dict] = None) -> TextStart:
        return TextStart(id=id or _make_id(), provider_metadata=provider_metadata)

    @staticmethod
    def text_delta(id: str, text: str, provider_metadata: Optional[dict] = None) -> TextDelta:
        return TextDelta(id=id, text=text, provider_metadata=provider_metadata)

    @staticmethod
    def text_end(id: str, text: Optional[str] = None, provider_metadata: Optional[dict] = None) -> TextEnd:
        return TextEnd(id=id, text=text, provider_metadata=provider_metadata)

    @staticmethod
    def reasoning_start(id: Optional[str] = None, provider_metadata: Optional[dict] = None) -> ReasoningStart:
        return ReasoningStart(id=id or _make_id(), provider_metadata=provider_metadata)

    @staticmethod
    def reasoning_delta(id: str, text: str, provider_metadata: Optional[dict] = None) -> ReasoningDelta:
        return ReasoningDelta(id=id, text=text, provider_metadata=provider_metadata)

    @staticmethod
    def reasoning_end(id: str, text: Optional[str] = None, provider_metadata: Optional[dict] = None) -> ReasoningEnd:
        return ReasoningEnd(id=id, text=text, provider_metadata=provider_metadata)

    @staticmethod
    def tool_input_start(
        id: Optional[str] = None,
        name: str = "",
        namespace: Optional[str] = None,
        provider_executed: Optional[bool] = None,
        provider_metadata: Optional[dict] = None,
    ) -> ToolInputStart:
        return ToolInputStart(id=id or _make_id(), name=name, namespace=namespace, provider_executed=provider_executed, provider_metadata=provider_metadata)

    @staticmethod
    def tool_input_delta(
        id: str,
        name: str,
        text: str,
        namespace: Optional[str] = None,
        input: Optional[Any] = None,
        provider_metadata: Optional[dict] = None,
    ) -> ToolInputDelta:
        return ToolInputDelta(id=id, name=name, namespace=namespace, text=text, input=input, provider_metadata=provider_metadata)

    @staticmethod
    def tool_input_end(
        id: str,
        name: str,
        namespace: Optional[str] = None,
        provider_metadata: Optional[dict] = None,
    ) -> ToolInputEnd:
        return ToolInputEnd(id=id, name=name, namespace=namespace, provider_metadata=provider_metadata)

    @staticmethod
    def tool_call(
        id: str,
        name: str,
        input: Any,
        namespace: Optional[str] = None,
        provider_executed: Optional[bool] = None,
        provider_metadata: Optional[dict] = None,
    ) -> ToolCall:
        return ToolCall(id=id, name=name, namespace=namespace, input=input, provider_executed=provider_executed, provider_metadata=provider_metadata)

    @staticmethod
    def tool_result(
        id: str,
        name: str,
        result: Any,
        namespace: Optional[str] = None,
        output: Optional[Any] = None,
        provider_executed: Optional[bool] = None,
        provider_metadata: Optional[dict] = None,
    ) -> ToolResult:
        return ToolResult(id=id, name=name, namespace=namespace, result=result, output=output, provider_executed=provider_executed, provider_metadata=provider_metadata)

    @staticmethod
    def tool_error(
        id: str,
        name: str,
        message: str,
        namespace: Optional[str] = None,
        error: Optional[Exception] = None,
        provider_metadata: Optional[dict] = None,
    ) -> ToolError:
        return ToolError(id=id, name=name, namespace=namespace, message=message, error=error, provider_metadata=provider_metadata)

    @staticmethod
    def step_start(index: int, provider_metadata: Optional[dict] = None) -> StepStart:
        return StepStart(index=index, provider_metadata=provider_metadata)

    @staticmethod
    def step_finish(
        index: int,
        reason: FinishReasonDetails,
        usage: Optional[Usage] = None,
        provider_metadata: Optional[dict] = None,
    ) -> StepFinish:
        return StepFinish(index=index, reason=reason, usage=usage, provider_metadata=provider_metadata)

    @staticmethod
    def finish(reason: FinishReasonDetails, usage: Optional[Usage] = None, provider_metadata: Optional[dict] = None) -> Finish:
        return Finish(reason=reason, usage=usage, provider_metadata=provider_metadata)

    @staticmethod
    def provider_error(
        message: str,
        classification: Optional[str] = None,
        provider_metadata: Optional[dict] = None,
    ) -> ProviderError:
        return ProviderError(message=message, classification=classification, provider_metadata=provider_metadata)


# Type guards
class LLMEventGuards:
    """Type guards for LLMEvent (mirrors Schema.toTaggedUnion guards)."""

    @staticmethod
    def is_text_start(event: LLMEvent) -> bool:
        return event.type == "text_start"

    @staticmethod
    def is_text_delta(event: LLMEvent) -> bool:
        return event.type == "text_delta"

    @staticmethod
    def is_text_end(event: LLMEvent) -> bool:
        return event.type == "text_end"

    @staticmethod
    def is_reasoning_start(event: LLMEvent) -> bool:
        return event.type == "reasoning_start"

    @staticmethod
    def is_reasoning_delta(event: LLMEvent) -> bool:
        return event.type == "reasoning_delta"

    @staticmethod
    def is_reasoning_end(event: LLMEvent) -> bool:
        return event.type == "reasoning_end"

    @staticmethod
    def is_tool_input_start(event: LLMEvent) -> bool:
        return event.type == "tool_input_start"

    @staticmethod
    def is_tool_input_delta(event: LLMEvent) -> bool:
        return event.type == "tool_input_delta"

    @staticmethod
    def is_tool_input_end(event: LLMEvent) -> bool:
        return event.type == "tool_input_end"

    @staticmethod
    def is_tool_call(event: LLMEvent) -> bool:
        return event.type == "tool_call"

    @staticmethod
    def is_tool_result(event: LLMEvent) -> bool:
        return event.type == "tool_result"

    @staticmethod
    def is_tool_error(event: LLMEvent) -> bool:
        return event.type == "tool_error"

    @staticmethod
    def is_step_start(event: LLMEvent) -> bool:
        return event.type == "step_start"

    @staticmethod
    def is_step_finish(event: LLMEvent) -> bool:
        return event.type == "step_finish"

    @staticmethod
    def is_finish(event: LLMEvent) -> bool:
        return event.type == "finish"

    @staticmethod
    def is_provider_error(event: LLMEvent) -> bool:
        return event.type == "provider_error"


# ---------------------------------------------------------------------------
# Response Assembly (fold events into response)
# ---------------------------------------------------------------------------

@dataclass
class ContentAssembly:
    """Assembled content fragment."""

    content_index: int
    text: str
    provider_metadata: Optional[dict] = None


@dataclass
class ToolInputAssembly:
    """Assembled tool input."""

    name: str
    namespace: Optional[str]
    text: str
    provider_metadata: Optional[dict] = None


@dataclass
class ResponseState:
    """State while folding events."""

    events: list[LLMEvent] = field(default_factory=list)
    message_content: list[dict] = field(default_factory=list)  # ContentPart dicts
    usage: Optional[Usage] = None
    finish_reason: Optional[FinishReasonDetails] = None
    text_parts: dict[str, ContentAssembly] = field(default_factory=dict)
    reasoning_parts: dict[str, ContentAssembly] = field(default_factory=dict)
    tool_inputs: dict[str, ToolInputAssembly] = field(default_factory=dict)


def empty_response_state() -> ResponseState:
    return ResponseState()


def append_event(state: ResponseState, event: LLMEvent) -> ResponseState:
    """Add event to state, update usage/finish_reason."""
    new_state = ResponseState(
        events=[*state.events, event],
        message_content=list(state.message_content),
        usage=state.usage,
        finish_reason=state.finish_reason,
        text_parts=dict(state.text_parts),
        reasoning_parts=dict(state.reasoning_parts),
        tool_inputs=dict(state.tool_inputs),
    )

    if isinstance(event, Finish):
        new_state.finish_reason = event.reason
        new_state.usage = event.usage or state.usage
        return new_state

    if isinstance(event, ProviderError):
        new_state.finish_reason = FinishReasonDetails(normalized=FinishReason.ERROR)
        return new_state

    if isinstance(event, StepFinish):
        new_state.usage = event.usage or state.usage
        return new_state

    if hasattr(event, "usage") and event.usage is not None:
        new_state.usage = event.usage

    return new_state


def ensure_text_part(state: ResponseState, id: str, provider_metadata: Optional[dict] = None) -> ResponseState:
    if id in state.text_parts:
        return state
    new_state = ResponseState(
        events=list(state.events),
        message_content=[*state.message_content, {"type": "text", "text": "", **({"provider_metadata": provider_metadata} if provider_metadata else {})}],
        usage=state.usage,
        finish_reason=state.finish_reason,
        text_parts={**state.text_parts, id: ContentAssembly(content_index=len(state.message_content), text="", provider_metadata=provider_metadata)},
        reasoning_parts=dict(state.reasoning_parts),
        tool_inputs=dict(state.tool_inputs),
    )
    return new_state


def replace_content(state: ResponseState, index: int, part: dict) -> ResponseState:
    new_content = list(state.message_content)
    new_content[index] = part
    return ResponseState(
        events=list(state.events),
        message_content=new_content,
        usage=state.usage,
        finish_reason=state.finish_reason,
        text_parts=dict(state.text_parts),
        reasoning_parts=dict(state.reasoning_parts),
        tool_inputs=dict(state.tool_inputs),
    )


def reduce_response_state(state: ResponseState, event: LLMEvent) -> ResponseState:
    """Fold a single event into response state."""
    next_state = append_event(state, event)

    if LLMEventGuards.is_text_start(event):
        return ensure_text_part(next_state, event.id, event.provider_metadata)

    if LLMEventGuards.is_text_delta(event):
        started = ensure_text_part(next_state, event.id, event.provider_metadata)
        current = started.text_parts[event.id]
        if not current:
            return started
        text = current.text + event.text
        provider_metadata = event.provider_metadata or current.provider_metadata
        return replace_content(
            started,
            current.content_index,
            {"type": "text", "text": text, **({"provider_metadata": provider_metadata} if provider_metadata else {})},
        )

    if LLMEventGuards.is_text_end(event):
        current = next_state.text_parts.get(event.id)
        if not current:
            return next_state
        text = event.text if event.text is not None else current.text
        provider_metadata = event.provider_metadata or current.provider_metadata
        return replace_content(
            next_state,
            current.content_index,
            {"type": "text", "text": text, **({"provider_metadata": provider_metadata} if provider_metadata else {})},
        )

    if LLMEventGuards.is_reasoning_start(event):
        return ensure_text_part(next_state, event.id, event.provider_metadata)  # Reuse for reasoning

    if LLMEventGuards.is_reasoning_delta(event):
        # Similar to text delta but with type "reasoning"
        if event.id not in next_state.reasoning_parts:
            next_state = ResponseState(
                events=list(next_state.events),
                message_content=[*next_state.message_content, {"type": "reasoning", "text": "", **({"provider_metadata": event.provider_metadata} if event.provider_metadata else {})}],
                usage=next_state.usage,
                finish_reason=next_state.finish_reason,
                text_parts=dict(next_state.text_parts),
                reasoning_parts={**next_state.reasoning_parts, event.id: ContentAssembly(content_index=len(next_state.message_content) - 1, text="", provider_metadata=event.provider_metadata)},
                tool_inputs=dict(next_state.tool_inputs),
            )
        current = next_state.reasoning_parts[event.id]
        text = current.text + event.text
        provider_metadata = event.provider_metadata or current.provider_metadata
        return replace_content(
            next_state,
            current.content_index,
            {"type": "reasoning", "text": text, **({"provider_metadata": provider_metadata} if provider_metadata else {})},
        )

    if LLMEventGuards.is_reasoning_end(event):
        current = next_state.reasoning_parts.get(event.id)
        if not current:
            return next_state
        text = event.text if event.text is not None else current.text
        provider_metadata = event.provider_metadata or current.provider_metadata
        return replace_content(
            next_state,
            current.content_index,
            {"type": "reasoning", "text": text, **({"provider_metadata": provider_metadata} if provider_metadata else {})},
        )

    if LLMEventGuards.is_tool_input_start(event):
        return ResponseState(
            events=list(next_state.events),
            message_content=list(next_state.message_content),
            usage=next_state.usage,
            finish_reason=next_state.finish_reason,
            text_parts=dict(next_state.text_parts),
            reasoning_parts=dict(next_state.reasoning_parts),
            tool_inputs={**next_state.tool_inputs, event.id: ToolInputAssembly(name=event.name, namespace=event.namespace, text="", provider_metadata=event.provider_metadata)},
        )

    if LLMEventGuards.is_tool_input_delta(event):
        current = next_state.tool_inputs.get(event.id, ToolInputAssembly(name=event.name, namespace=event.namespace, text=""))
        return ResponseState(
            events=list(next_state.events),
            message_content=list(next_state.message_content),
            usage=next_state.usage,
            finish_reason=next_state.finish_reason,
            text_parts=dict(next_state.text_parts),
            reasoning_parts=dict(next_state.reasoning_parts),
            tool_inputs={**next_state.tool_inputs, event.id: ToolInputAssembly(name=event.name, namespace=event.namespace, text=current.text + event.text, provider_metadata=event.provider_metadata)},
        )

    if LLMEventGuards.is_tool_input_end(event):
        current = next_state.tool_inputs.get(event.id, ToolInputAssembly(name=event.name, namespace=event.namespace, text=""))
        return ResponseState(
            events=list(next_state.events),
            message_content=list(next_state.message_content),
            usage=next_state.usage,
            finish_reason=next_state.finish_reason,
            text_parts=dict(next_state.text_parts),
            reasoning_parts=dict(next_state.reasoning_parts),
            tool_inputs={**next_state.tool_inputs, event.id: ToolInputAssembly(name=event.name, namespace=event.namespace, text=current.text, provider_metadata=event.provider_metadata or current.provider_metadata)},
        )

    if LLMEventGuards.is_tool_call(event):
        # Remove finished tool input
        tool_inputs = dict(next_state.tool_inputs)
        tool_inputs.pop(event.id, None)
        tool_call_part = {
            "type": "tool_call",
            "id": event.id,
            "name": event.name,
            "input": event.input,
            **({"namespace": event.namespace} if event.namespace else {}),
            **({"provider_executed": event.provider_executed} if event.provider_executed is not None else {}),
            **({"provider_metadata": event.provider_metadata} if event.provider_metadata else {}),
        }
        return ResponseState(
            events=list(next_state.events),
            message_content=[*next_state.message_content, tool_call_part],
            usage=next_state.usage,
            finish_reason=next_state.finish_reason,
            text_parts=dict(next_state.text_parts),
            reasoning_parts=dict(next_state.reasoning_parts),
            tool_inputs=tool_inputs,
        )

    if LLMEventGuards.is_tool_result(event):
        tool_result_part = {
            "type": "tool_result",
            "id": event.id,
            "name": event.name,
            "result": event.result,
            **({"namespace": event.namespace} if event.namespace else {}),
            **({"provider_executed": event.provider_executed} if event.provider_executed is not None else {}),
            **({"provider_metadata": event.provider_metadata} if event.provider_metadata else {}),
        }
        if event.output is not None:
            tool_result_part["output"] = event.output
        return ResponseState(
            events=list(next_state.events),
            message_content=[*next_state.message_content, tool_result_part],
            usage=next_state.usage,
            finish_reason=next_state.finish_reason,
            text_parts=dict(next_state.text_parts),
            reasoning_parts=dict(next_state.reasoning_parts),
            tool_inputs=dict(next_state.tool_inputs),
        )

    if LLMEventGuards.is_tool_error(event):
        tool_inputs = dict(next_state.tool_inputs)
        tool_inputs.pop(event.id, None)
        return ResponseState(
            events=list(next_state.events),
            message_content=list(next_state.message_content),
            usage=next_state.usage,
            finish_reason=next_state.finish_reason,
            text_parts=dict(next_state.text_parts),
            reasoning_parts=dict(next_state.reasoning_parts),
            tool_inputs=tool_inputs,
        )

    return next_state


@dataclass
class LLMResponse:
    """Completed response assembled from events."""

    message: dict  # {"role": "assistant", "content": [...]}
    events: list[LLMEvent]
    usage: Optional[Usage]
    finish_reason: FinishReasonDetails

    @property
    def text(self) -> str:
        """Concatenated assistant text."""
        return "".join(
            part.get("text", "") for part in self.message.get("content", []) if part.get("type") == "text"
        )

    @property
    def reasoning(self) -> str:
        """Concatenated reasoning text."""
        return "".join(
            part.get("text", "") for part in self.message.get("content", []) if part.get("type") == "reasoning"
        )

    @property
    def tool_calls(self) -> list[dict]:
        """Completed tool calls from events."""
        return [e for e in self.events if LLMEventGuards.is_tool_call(e)]


def complete_response(state: ResponseState) -> Optional[LLMResponse]:
    """Return completed response only after terminal event."""
    if state.finish_reason is None:
        return None
    return LLMResponse(
        message={"role": "assistant", "content": state.message_content},
        events=state.events,
        usage=state.usage,
        finish_reason=state.finish_reason,
    )


from functools import reduce

# ... (keep existing code)

def fold_events(events: list[LLMEvent]) -> Optional[LLMResponse]:
    """Fold collected events into a response."""
    return complete_response(
        reduce(reduce_response_state, events, empty_response_state())
    )


# Backward-compatible exports
__all__ = [
    "FinishReason",
    "FinishReasonDetails",
    "Usage",
    "LLMEvent",
    "TextStart",
    "TextDelta",
    "TextEnd",
    "ReasoningStart",
    "ReasoningDelta",
    "ReasoningEnd",
    "ToolInputStart",
    "ToolInputDelta",
    "ToolInputEnd",
    "ToolCall",
    "ToolResult",
    "ToolError",
    "StepStart",
    "StepFinish",
    "Finish",
    "ProviderError",
    "LLMEventFactory",
    "LLMEventGuards",
    "ResponseState",
    "LLMResponse",
    "empty_response_state",
    "reduce_response_state",
    "complete_response",
    "fold_events",
]