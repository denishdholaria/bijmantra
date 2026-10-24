"""Provider Error Classification & Retry Logic.

Ported from OpenCode's provider-error.ts and schema/errors.ts.
Provides structured error handling with automatic retry classification.
"""

from __future__ import annotations

import logging
from dataclasses import dataclass, field
from enum import Enum
from typing import Any, Optional, Callable, Awaitable

from app.modules.ai.adapters.events import Usage

logger = logging.getLogger(__name__)


class AIErrorReason(str, Enum):
    """Classified error reasons for provider failures."""

    # Retryable (transient)
    RATE_LIMIT = "rate_limit"
    TIMEOUT = "timeout"
    CONNECTION_ERROR = "connection_error"
    SERVER_ERROR = "server_error"  # 5xx
    MODEL_OVERLOADED = "model_overloaded"

    # Non-retryable (permanent)
    AUTHENTICATION = "authentication"
    PERMISSION_DENIED = "permission_denied"
    NOT_FOUND = "not_found"
    INVALID_REQUEST = "invalid_request"
    CONTEXT_OVERFLOW = "context_overflow"
    CONTENT_FILTER = "content_filter"
    BILLING = "billing"
    QUOTA_EXCEEDED = "quota_exceeded"
    MODEL_DEPRECATED = "model_deprecated"

    # Special
    CONTEXT_OVERFLOW_RETRYABLE = "context_overflow_retryable"  # Can retry with compaction
    UNKNOWN = "unknown"


@dataclass
class AIError(Exception):
    """Structured AI provider error with classification."""

    reason: AIErrorReason
    message: str
    provider: Optional[str] = None
    route: Optional[str] = None
    http_status: Optional[int] = None
    http_body: Optional[dict] = None
    cause: Optional[Exception] = None
    # For context overflow: suggested compaction strategy
    compaction_suggestion: Optional[str] = None

    def __str__(self) -> str:
        parts = [f"[{self.reason.value}]"]
        if self.provider:
            parts.append(f"{self.provider}")
        if self.route:
            parts.append(f"/{self.route}")
        parts.append(self.message)
        return " ".join(parts)

    @property
    def is_retryable(self) -> bool:
        """Whether this error is retryable."""
        return self.reason in RETRYABLE_REASONS

    @property
    def is_context_overflow(self) -> bool:
        return self.reason in (AIErrorReason.CONTEXT_OVERFLOW, AIErrorReason.CONTEXT_OVERFLOW_RETRYABLE)

    @property
    def is_rate_limit(self) -> bool:
        return self.reason == AIErrorReason.RATE_LIMIT


# Retryable error reasons
RETRYABLE_REASONS = frozenset({
    AIErrorReason.RATE_LIMIT,
    AIErrorReason.TIMEOUT,
    AIErrorReason.CONNECTION_ERROR,
    AIErrorReason.SERVER_ERROR,
    AIErrorReason.MODEL_OVERLOADED,
    AIErrorReason.CONTEXT_OVERFLOW_RETRYABLE,
})


def classify_provider_error(
    provider: str,
    route: str,
    http_status: int,
    body: Any,
    default_message: str = "Provider error",
) -> AIError:
    """Classify provider error from HTTP response."""

    # Extract error message from body
    error_message = default_message
    error_code = None
    error_type = None

    if isinstance(body, dict):
        # OpenAI format
        if "error" in body:
            err = body["error"]
            error_message = err.get("message", default_message)
            error_code = err.get("code")
            error_type = err.get("type")
        # Anthropic format
        elif "message" in body:
            error_message = body.get("message", default_message)
        # Generic
        elif "error" in body and isinstance(body["error"], str):
            error_message = body["error"]

    # Classify by status code
    if http_status == 401:
        return AIError(
            reason=AIErrorReason.AUTHENTICATION,
            message=error_message,
            provider=provider,
            route=route,
            http_status=http_status,
            http_body=body if isinstance(body, dict) else None,
        )
    if http_status == 403:
        return AIError(
            reason=AIErrorReason.PERMISSION_DENIED,
            message=error_message,
            provider=provider,
            route=route,
            http_status=http_status,
            http_body=body if isinstance(body, dict) else None,
        )
    if http_status == 404:
        return AIError(
            reason=AIErrorReason.NOT_FOUND,
            message=error_message,
            provider=provider,
            route=route,
            http_status=http_status,
        )
    if http_status == 429:
        return AIError(
            reason=AIErrorReason.RATE_LIMIT,
            message=error_message,
            provider=provider,
            route=route,
            http_status=http_status,
            http_body=body if isinstance(body, dict) else None,
        )
    if 500 <= http_status < 600:
        return AIError(
            reason=AIErrorReason.SERVER_ERROR,
            message=error_message,
            provider=provider,
            route=route,
            http_status=http_status,
            http_body=body if isinstance(body, dict) else None,
        )

    # Classify by error code/type (OpenAI/Anthropic)
    if error_code:
        if error_code in ("context_length_exceeded", "max_tokens", "context_overflow"):
            return AIError(
                reason=AIErrorReason.CONTEXT_OVERFLOW_RETRYABLE,
                message=error_message,
                provider=provider,
                route=route,
                http_status=http_status,
                compaction_suggestion="trigger",
            )
        if error_code in ("rate_limit_exceeded", "quota_exceeded"):
            return AIError(
                reason=AIErrorReason.RATE_LIMIT,
                message=error_message,
                provider=provider,
                route=route,
                http_status=http_status,
            )
        if error_code in ("invalid_api_key", "authentication_error"):
            return AIError(
                reason=AIErrorReason.AUTHENTICATION,
                message=error_message,
                provider=provider,
                route=route,
                http_status=http_status,
            )
        if error_code in ("content_filter", "policy_violation"):
            return AIError(
                reason=AIErrorReason.CONTENT_FILTER,
                message=error_message,
                provider=provider,
                route=route,
                http_status=http_status,
            )
        if error_code in ("model_not_found", "model_deprecated"):
            return AIError(
                reason=AIErrorReason.MODEL_DEPRECATED,
                message=error_message,
                provider=provider,
                route=route,
                http_status=http_status,
            )
        if error_code in ("billing_hard_limit", "insufficient_quota"):
            return AIError(
                reason=AIErrorReason.BILLING,
                message=error_message,
                provider=provider,
                route=route,
                http_status=http_status,
            )

    if error_type:
        if error_type in ("invalid_request_error", "bad_request"):
            return AIError(
                reason=AIErrorReason.INVALID_REQUEST,
                message=error_message,
                provider=provider,
                route=route,
                http_status=http_status,
            )

    # Default
    return AIError(
        reason=AIErrorReason.UNKNOWN,
        message=error_message,
        provider=provider,
        route=route,
        http_status=http_status,
        http_body=body if isinstance(body, dict) else None,
    )


# ---------------------------------------------------------------------------
# Retry Policy
# ---------------------------------------------------------------------------

@dataclass
class RetryPolicy:
    """Retry policy for provider calls."""

    max_attempts: int = 3
    base_delay: float = 1.0  # seconds
    max_delay: float = 60.0
    exponential_base: float = 2.0
    jitter: float = 0.1
    retryable_reasons: frozenset[AIErrorReason] = RETRYABLE_REASONS

    def should_retry(self, error: AIError, attempt: int) -> bool:
        """Check if error should be retried."""
        if attempt >= self.max_attempts:
            return False
        return error.reason in self.retryable_reasons

    def get_delay(self, attempt: int) -> float:
        """Calculate delay for attempt (with jitter)."""
        import random
        delay = min(self.base_delay * (self.exponential_base ** attempt), self.max_delay)
        jitter_amount = delay * self.jitter
        return delay + random.uniform(-jitter_amount, jitter_amount)


async def execute_with_retry(
    operation: Callable[[], Awaitable[Any]],
    policy: RetryPolicy,
    on_retry: Optional[Callable[[AIError, int, float], Awaitable[None]]] = None,
) -> Any:
    """Execute operation with retry policy."""
    attempt = 0
    while True:
        try:
            return await operation()
        except AIError as e:
            if not policy.should_retry(e, attempt):
                raise
            delay = policy.get_delay(attempt)
            logger.warning(
                f"Retrying {e.provider}/{e.route} after {delay:.1f}s "
                f"(attempt {attempt + 1}/{policy.max_attempts}): {e}"
            )
            if on_retry:
                await on_retry(e, attempt, delay)
            await asyncio.sleep(delay)
            attempt += 1
        except Exception as e:
            # Wrap unexpected errors
            raise AIError(
                reason=AIErrorReason.UNKNOWN,
                message=str(e),
                cause=e,
            )


import asyncio


# ---------------------------------------------------------------------------
# Context Overflow Handling
# ---------------------------------------------------------------------------

@dataclass
class CompactionOptions:
    """Options for context compaction."""

    mechanism: str = "trigger"  # "endpoint" or "trigger"
    preserve_recent: int = 10  # messages to preserve
    preserve_system: bool = True
    preserve_tool_calls: bool = True
    max_compaction_tokens: Optional[int] = None


async def handle_context_overflow(
    error: AIError,
    messages: list[dict],
    config: dict,
    compact_fn: Callable[[list[dict], CompactionOptions], Awaitable[list[dict]]],
) -> list[dict]:
    """Handle context overflow by compacting messages."""
    if not error.is_context_overflow:
        raise error

    logger.info(f"Context overflow detected, compacting: {error.message}")

    options = CompactionOptions(
        mechanism=error.compaction_suggestion or "trigger",
    )

    compacted = await compact_fn(messages, options)
    logger.info(f"Compacted from {len(messages)} to {len(compacted)} messages")
    return compacted


__all__ = [
    "AIErrorReason",
    "AIError",
    "RETRYABLE_REASONS",
    "classify_provider_error",
    "RetryPolicy",
    "execute_with_retry",
    "CompactionOptions",
    "handle_context_overflow",
]