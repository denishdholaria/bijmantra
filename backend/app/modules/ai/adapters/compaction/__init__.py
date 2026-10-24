"""Context Compaction for Long Conversations.

Ported from OpenCode's compaction system.
Handles context overflow by compacting conversation history.
"""

from __future__ import annotations

import logging
from abc import ABC, abstractmethod
from dataclasses import dataclass, field
from typing import Any, Optional, Callable, Awaitable

from app.modules.ai.adapters.events import LLMEvent, LLMEventFactory, FinishReason, FinishReasonDetails, Usage

logger = logging.getLogger(__name__)


@dataclass
class CompactionOptions:
    """Options for compaction."""

    mechanism: str = "trigger"  # "endpoint" or "trigger"
    preserve_recent: int = 10  # Number of recent messages to preserve
    preserve_system: bool = True
    preserve_tool_calls: bool = True
    preserve_reasoning: bool = True
    max_compaction_tokens: Optional[int] = None
    summary_model: Optional[str] = None
    summary_provider: Optional[str] = None


@dataclass
class CompactionResult:
    """Result of compaction operation."""

    messages: list[dict]  # Compacted messages
    compaction_event: Optional[LLMEvent] = None  # Compaction event for history
    tokens_saved: int = 0


# ---------------------------------------------------------------------------
# Compaction Strategies
# ---------------------------------------------------------------------------

class CompactionStrategy(ABC):
    """Abstract compaction strategy."""

    @abstractmethod
    async def compact(
        self,
        messages: list[dict],
        options: CompactionOptions,
        config: dict,
    ) -> CompactionResult:
        """Compact messages."""
        pass


class SummarizationCompaction(CompactionStrategy):
    """Compact by summarizing older messages using an LLM."""

    def __init__(
        self,
        summarizer: Callable[[list[dict], CompactionOptions, LLMConfig], Awaitable[str]],
    ) -> None:
        self.summarizer = summarizer

    async def compact(
        self,
        messages: list[dict],
        options: CompactionOptions,
        config: dict,
    ) -> CompactionResult:
        if len(messages) <= options.preserve_recent:
            return CompactionResult(messages=messages, tokens_saved=0)

        # Split messages
        preserved = messages[-options.preserve_recent:]
        to_summarize = messages[:-options.preserve_recent]

        # Filter what to summarize
        filtered = []
        for msg in to_summarize:
            role = msg.get("role", "")
            if role == "system" and not options.preserve_system:
                continue
            if msg.get("tool_calls") and not options.preserve_tool_calls:
                continue
            if msg.get("type") == "reasoning" and not options.preserve_reasoning:
                continue
            filtered.append(msg)

        if not filtered:
            return CompactionResult(messages=messages, tokens_saved=0)

        # Generate summary
        summary_text = await self.summarizer(filtered, options, config)

        # Create summary message
        summary_msg = {
            "role": "system",
            "content": f"[Previous conversation summary]\n{summary_text}",
            "type": "compaction_summary",
        }

        # Preserve system messages at the start
        system_msgs = [m for m in messages if m.get("role") == "system"] if options.preserve_system else []

        # Calculate approximate tokens saved
        original_tokens = sum(len(str(m.get("content", ""))) // 4 for m in filtered)
        summary_tokens = len(summary_text) // 4
        tokens_saved = max(0, original_tokens - summary_tokens)

        new_messages = system_msgs + [summary_msg] + preserved

        compaction_event = LLMEventFactory.text_start("compaction-summary")
        # We'd need to emit the summary as text_delta/text_end in practice

        return CompactionResult(
            messages=new_messages,
            compaction_event=compaction_event,
            tokens_saved=tokens_saved,
        )


class TruncationCompaction(CompactionStrategy):
    """Compact by simply truncating older messages (fast, no LLM call)."""

    def __init__(self, system_prompt: Optional[str] = None) -> None:
        self.system_prompt = system_prompt

    async def compact(
        self,
        messages: list[dict],
        options: CompactionOptions,
        config: dict,
    ) -> CompactionResult:
        if len(messages) <= options.preserve_recent:
            return CompactionResult(messages=messages, tokens_saved=0)

        preserved = messages[-options.preserve_recent:]

        # Keep system prompt if configured
        system_msgs = []
        if options.preserve_system:
            system_msgs = [m for m in messages if m.get("role") == "system"]
        elif self.system_prompt:
            system_msgs = [{"role": "system", "content": self.system_prompt}]

        # Calculate tokens saved
        to_remove = messages[:-options.preserve_recent]
        if not options.preserve_system:
            to_remove = [m for m in to_remove if m.get("role") != "system"]
        original_tokens = sum(len(str(m.get("content", ""))) // 4 for m in to_remove)

        new_messages = system_msgs + preserved

        return CompactionResult(
            messages=new_messages,
            tokens_saved=original_tokens,
        )


class SlidingWindowCompaction(CompactionStrategy):
    """Compact using sliding window with optional summary injection."""

    def __init__(
        self,
        window_size: int = 20,
        summary_every: int = 10,
        summarizer: Optional[Callable[[list[dict]], Awaitable[str]]] = None,
    ) -> None:
        self.window_size = window_size
        self.summary_every = summary_every
        self.summarizer = summarizer

    async def compact(
        self,
        messages: list[dict],
        options: CompactionOptions,
        config: dict,
    ) -> CompactionResult:
        if len(messages) <= self.window_size:
            return CompactionResult(messages=messages, tokens_saved=0)

        # Keep system messages
        system_msgs = [m for m in messages if m.get("role") == "system"]
        non_system = [m for m in messages if m.get("role") != "system"]

        # Calculate how many summaries we need
        excess = len(non_system) - self.window_size
        if excess <= 0:
            return CompactionResult(messages=messages, tokens_saved=0)

        # Take messages to summarize
        to_summarize = non_system[:excess]
        remaining = non_system[excess:]

        summary_text = None
        if self.summarizer:
            summary_text = await self.summarizer(to_summarize)
        else:
            # Simple truncation summary
            summary_text = f"[... {len(to_summarize)} earlier messages omitted ...]"

        summary_msg = {
            "role": "system",
            "content": summary_text,
            "type": "compaction_summary",
        }

        tokens_saved = sum(len(str(m.get("content", ""))) // 4 for m in to_summarize)
        summary_tokens = len(summary_text) // 4
        tokens_saved = max(0, tokens_saved - summary_tokens)

        new_messages = system_msgs + [summary_msg] + remaining

        return CompactionResult(
            messages=new_messages,
            tokens_saved=tokens_saved,
        )


# ---------------------------------------------------------------------------
# Compaction Manager
# ---------------------------------------------------------------------------

@dataclass
class CompactionManager:
    """Manages compaction for a conversation."""

    strategy: CompactionStrategy
    default_options: CompactionOptions = field(default_factory=CompactionOptions)

    async def maybe_compact(
        self,
        messages: list[dict],
        options: Optional[CompactionOptions] = None,
    ) -> list[dict]:
        """Compact request messages if needed."""
        opts = options or self.default_options

        # Check if compaction is needed (based on max_tokens)
        if opts.max_compaction_tokens:
            estimated = self._estimate_tokens(messages)
            if estimated <= opts.max_compaction_tokens:
                return messages

        # Perform compaction
        result = await self.strategy.compact(messages, opts, {})

        if result.tokens_saved > 0:
            logger.info(f"Compacted conversation: saved ~{result.tokens_saved} tokens")
            return result.messages

        return messages

    def _estimate_tokens(self, messages: list[dict]) -> int:
        """Rough token estimation."""
        total = 0
        for msg in messages:
            content = msg.get("content", "")
            if isinstance(content, list):
                for part in content:
                    if isinstance(part, dict) and part.get("type") == "text":
                        total += len(part.get("text", "")) // 4
            else:
                total += len(str(content)) // 4
        return total


# ---------------------------------------------------------------------------
# Endpoint Compaction (provider-native)
# ---------------------------------------------------------------------------

class EndpointCompaction:
    """Handle provider-native compaction endpoints (e.g., OpenAI Responses API)."""

    def __init__(self, executor: Callable[[dict], Awaitable[dict]]) -> None:
        self.executor = executor

    async def compact(
        self,
        messages: list[dict],
        model: str,
        options: CompactionOptions,
    ) -> CompactionResult:
        """Call provider's compaction endpoint."""
        # Build compaction request
        compact_request = {
            "model": model,
            "messages": messages,
            "max_tokens": options.max_compaction_tokens or 4096,
        }

        response = await self.executor(compact_request)

        # Parse response (provider-specific)
        if "replacement" in response:
            # OpenAI Responses API format
            replacement = response["replacement"]
            return CompactionResult(
                messages=replacement,
                tokens_saved=0,  # Unknown
            )
        elif "compacted_messages" in response:
            return CompactionResult(
                messages=response["compacted_messages"],
                tokens_saved=response.get("tokens_saved", 0),
            )

        return CompactionResult(messages=messages, tokens_saved=0)


# ---------------------------------------------------------------------------
# Factory Functions
# ---------------------------------------------------------------------------

def create_summarization_compactor(
    model: str,
    provider: str,
    api_key: str,
    base_url: Optional[str] = None,
) -> SummarizationCompaction:
    """Create summarization compactor with LLM summarizer."""
    from app.modules.ai.adapters import providers

    async def summarize(messages: list[dict], options: CompactionOptions, config: dict) -> str:
        # Use a smaller/faster model for summarization
        provider_instance = getattr(providers, provider, None)
        if not provider_instance:
            raise ValueError(f"Unknown provider: {provider}")

        summary_model = options.summary_model or model
        model_instance = provider_instance.model(summary_model)

        # Build summarization prompt
        prompt = "Summarize the following conversation concisely, preserving key facts and decisions:\n\n"
        for msg in messages:
            role = msg.get("role", "unknown")
            content = msg.get("content", "")
            if isinstance(content, list):
                content = " ".join(p.get("text", "") for p in content if p.get("type") == "text")
            prompt += f"{role}: {content}\n\n"

        prompt += "\nSummary:"

        result = await model_instance.generate([{"role": "user", "content": prompt}])
        return result.content if result else "[Summary unavailable]"

    return SummarizationCompaction(summarize)


def create_compaction_manager(
    strategy_name: str = "sliding_window",
    **kwargs,
) -> CompactionManager:
    """Create compaction manager with specified strategy."""
    if strategy_name == "summarization":
        strategy = SummarizationCompaction(kwargs.get("summarizer"))
    elif strategy_name == "truncation":
        strategy = TruncationCompaction(kwargs.get("system_prompt"))
    elif strategy_name == "sliding_window":
        strategy = SlidingWindowCompaction(
            window_size=kwargs.get("window_size", 20),
            summary_every=kwargs.get("summary_every", 10),
            summarizer=kwargs.get("summarizer"),
        )
    else:
        raise ValueError(f"Unknown strategy: {strategy_name}")

    return CompactionManager(
        strategy=strategy,
        default_options=CompactionOptions(**kwargs),
    )


__all__ = [
    "CompactionOptions",
    "CompactionResult",
    "CompactionStrategy",
    "SummarizationCompaction",
    "TruncationCompaction",
    "SlidingWindowCompaction",
    "CompactionManager",
    "EndpointCompaction",
    "create_summarization_compactor",
    "create_compaction_manager",
]