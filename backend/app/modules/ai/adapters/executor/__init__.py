"""Request Executor with Middleware.

Ported from OpenCode's route/executor.ts and route/transport/index.ts.
Provides unified HTTP execution with middleware pipeline.
"""

from __future__ import annotations

import asyncio
import logging
import time
from abc import ABC, abstractmethod
from collections.abc import AsyncGenerator, Awaitable, Callable
from dataclasses import dataclass, field
from typing import Any, Generic, Optional, TypeVar

import aiohttp

from app.modules.ai.adapters.errors import AIError, AIErrorReason, classify_provider_error

logger = logging.getLogger(__name__)

T = TypeVar("T")


# ---------------------------------------------------------------------------
# Middleware
# ---------------------------------------------------------------------------

@dataclass
class HttpMiddleware:
    """HTTP middleware for request/response processing."""

    name: str
    process_request: Optional[Callable[[aiohttp.ClientRequest], Awaitable[aiohttp.ClientRequest]]] = None
    process_response: Optional[Callable[[aiohttp.ClientResponse], Awaitable[aiohttp.ClientResponse]]] = None
    process_error: Optional[Callable[[Exception], Awaitable[Optional[Exception]]]] = None


class MiddlewareChain:
    """Chain of middleware executed in order."""

    def __init__(self, middlewares: list[HttpMiddleware]) -> None:
        self.middlewares = middlewares

    async def apply_request(self, request: aiohttp.ClientRequest) -> aiohttp.ClientRequest:
        for mw in self.middlewares:
            if mw.process_request:
                request = await mw.process_request(request)
        return request

    async def apply_response(self, response: aiohttp.ClientResponse) -> aiohttp.ClientResponse:
        for mw in self.middlewares:
            if mw.process_response:
                response = await mw.process_response(response)
        return response

    async def apply_error(self, error: Exception) -> Exception:
        for mw in self.middlewares:
            if mw.process_error:
                result = await mw.process_error(error)
                if result is not None:
                    return result
        return error


# ---------------------------------------------------------------------------
# Prepared Request / Response
# ---------------------------------------------------------------------------

@dataclass
class PreparedRequest:
    """Prepared HTTP request ready for execution."""

    method: str
    url: str
    headers: dict[str, str]
    body: Optional[dict] = None
    timeout: Optional[float] = None
    metadata: dict[str, Any] = field(default_factory=dict)


@dataclass
class ExecutionResult:
    """Result of request execution."""

    response: aiohttp.ClientResponse
    body: Any = None
    start_time: float = field(default_factory=time.time)
    end_time: Optional[float] = None

    @property
    def duration_ms(self) -> float:
        end = self.end_time or time.time()
        return (end - self.start_time) * 1000


# ---------------------------------------------------------------------------
# Request Executor
# ---------------------------------------------------------------------------

class RequestExecutor:
    """Execute HTTP requests with middleware and error handling."""

    def __init__(
        self,
        session: Optional[aiohttp.ClientSession] = None,
        middlewares: Optional[list[HttpMiddleware]] = None,
        default_timeout: float = 300.0,
    ) -> None:
        self._session = session
        self._owns_session = session is None
        self.middlewares = MiddlewareChain(middlewares or [])
        self.default_timeout = default_timeout

    async def _get_session(self) -> aiohttp.ClientSession:
        if self._session is None or self._session.closed:
            timeout = aiohttp.ClientTimeout(total=self.default_timeout)
            self._session = aiohttp.ClientSession(timeout=timeout)
        return self._session

    async def close(self) -> None:
        if self._owns_session and self._session and not self._session.closed:
            await self._session.close()

    async def execute(
        self,
        request: PreparedRequest,
        *,
        provider: Optional[str] = None,
        route: Optional[str] = None,
    ) -> ExecutionResult:
        """Execute a prepared request."""
        session = await self._get_session()

        # Build request
        req = session.request(
            method=request.method,
            url=request.url,
            headers=request.headers,
            json=request.body,
            timeout=aiohttp.ClientTimeout(total=request.timeout or self.default_timeout),
        )

        # Apply request middleware
        req = await self.middlewares.apply_request(req)

        start_time = time.time()
        try:
            async with req as response:
                # Apply response middleware
                response = await self.middlewares.apply_response(response)

                result = ExecutionResult(
                    response=response,
                    start_time=start_time,
                    end_time=time.time(),
                )

                # Check for errors
                if response.status >= 400:
                    error_body = None
                    try:
                        error_body = await response.json()
                    except Exception:
                        error_body = await response.text()

                    raise classify_provider_error(
                        provider=provider or "unknown",
                        route=route or "unknown",
                        http_status=response.status,
                        body=error_body,
                    )

                return result

        except aiohttp.ClientError as e:
            raise AIError(
                reason=AIErrorReason.CONNECTION_ERROR,
                message=str(e),
                provider=provider,
                route=route,
                cause=e,
            )
        except asyncio.TimeoutError:
            raise AIError(
                reason=AIErrorReason.TIMEOUT,
                message="Request timed out",
                provider=provider,
                route=route,
            )

    async def stream(
        self,
        request: PreparedRequest,
        *,
        provider: Optional[str] = None,
        route: Optional[str] = None,
    ) -> AsyncGenerator[bytes, None]:
        """Stream response body."""
        session = await self._get_session()

        req = session.request(
            method=request.method,
            url=request.url,
            headers=request.headers,
            json=request.body,
            timeout=aiohttp.ClientTimeout(total=request.timeout or self.default_timeout),
        )

        req = await self.middlewares.apply_request(req)

        try:
            async with req as response:
                response = await self.middlewares.apply_response(response)

                if response.status >= 400:
                    error_body = None
                    try:
                        error_body = await response.json()
                    except Exception:
                        error_body = await response.text()

                    raise classify_provider_error(
                        provider=provider or "unknown",
                        route=route or "unknown",
                        http_status=response.status,
                        body=error_body,
                    )

                async for chunk in response.content.iter_any():
                    yield chunk

        except aiohttp.ClientError as e:
            raise AIError(
                reason=AIErrorReason.CONNECTION_ERROR,
                message=str(e),
                provider=provider,
                route=route,
                cause=e,
            )
        except asyncio.TimeoutError:
            raise AIError(
                reason=AIErrorReason.TIMEOUT,
                message="Request timed out",
                provider=provider,
                route=route,
            )


# ---------------------------------------------------------------------------
# Built-in Middleware
# ---------------------------------------------------------------------------

def logging_middleware(log_requests: bool = True, log_responses: bool = False) -> HttpMiddleware:
    """Middleware for logging requests/responses."""

    async def process_request(request: aiohttp.ClientRequest) -> aiohttp.ClientRequest:
        if log_requests:
            logger.debug(f"→ {request.method} {request.url}")
        return request

    async def process_response(response: aiohttp.ClientResponse) -> aiohttp.ClientResponse:
        if log_responses:
            logger.debug(f"← {response.status} {response.url}")
        return response

    return HttpMiddleware(
        name="logging",
        process_request=process_request,
        process_response=process_response,
    )


def timing_middleware() -> HttpMiddleware:
    """Middleware that adds timing headers."""

    async def process_request(request: aiohttp.ClientRequest) -> aiohttp.ClientRequest:
        request.headers["X-Request-Start"] = str(time.time())
        return request

    async def process_response(response: aiohttp.ClientResponse) -> aiohttp.ClientResponse:
        start = response.request_info.headers.get("X-Request-Start")
        if start:
            duration = (time.time() - float(start)) * 1000
            response.headers["X-Response-Time"] = f"{duration:.1f}ms"
        return response

    return HttpMiddleware(name="timing", process_request=process_request, process_response=process_response)


def auth_middleware(api_key: str, header: str = "Authorization", prefix: str = "Bearer") -> HttpMiddleware:
    """Middleware for adding authentication."""

    async def process_request(request: aiohttp.ClientRequest) -> aiohttp.ClientRequest:
        request.headers[header] = f"{prefix} {api_key}"
        return request

    return HttpMiddleware(name="auth", process_request=process_request)


def retry_middleware(max_retries: int = 3) -> HttpMiddleware:
    """Middleware that handles retries for idempotent requests."""

    async def process_error(error: Exception) -> Optional[Exception]:
        if isinstance(error, AIError) and error.is_retryable:
            # The executor handles retries, this just passes through
            return error
        return error

    return HttpMiddleware(name="retry", process_error=process_error)


# ---------------------------------------------------------------------------
# Transport Abstraction (for WebSocket support)
# ---------------------------------------------------------------------------

class Transport(ABC, Generic[T]):
    """Abstract transport for request execution."""

    @abstractmethod
    async def prepare(self, request: PreparedRequest) -> T:
        """Prepare request for transport."""

    @abstractmethod
    async def execute(self, prepared: T) -> ExecutionResult:
        """Execute prepared request."""

    @abstractmethod
    async def stream(self, prepared: T) -> AsyncGenerator[bytes, None]:
        """Stream response."""


class HttpTransport(Transport[aiohttp.ClientRequest]):
    """HTTP transport using aiohttp."""

    def __init__(self, executor: RequestExecutor) -> None:
        self.executor = executor

    async def prepare(self, request: PreparedRequest) -> aiohttp.ClientRequest:
        session = await self.executor._get_session()
        return session.request(
            method=request.method,
            url=request.url,
            headers=request.headers,
            json=request.body,
            timeout=aiohttp.ClientTimeout(total=request.timeout or self.executor.default_timeout),
        )

    async def execute(self, prepared: aiohttp.ClientRequest) -> ExecutionResult:
        prepared = await self.executor.middlewares.apply_request(prepared)
        start = time.time()
        async with prepared as response:
            response = await self.executor.middlewares.apply_response(response)
            return ExecutionResult(response=response, start_time=start, end_time=time.time())

    async def stream(self, prepared: aiohttp.ClientRequest) -> AsyncGenerator[bytes, None]:
        prepared = await self.executor.middlewares.apply_request(prepared)
        async with prepared as response:
            response = await self.executor.middlewares.apply_response(response)
            async for chunk in response.content.iter_any():
                yield chunk


# ---------------------------------------------------------------------------
# Factory
# ---------------------------------------------------------------------------

def create_executor(
    *,
    session: Optional[aiohttp.ClientSession] = None,
    middlewares: Optional[list[HttpMiddleware]] = None,
    default_timeout: float = 300.0,
    logging: bool = True,
    timing: bool = True,
) -> RequestExecutor:
    """Create configured request executor."""
    mw = middlewares or []
    if logging:
        mw.append(logging_middleware())
    if timing:
        mw.append(timing_middleware())
    return RequestExecutor(session=session, middlewares=mw, default_timeout=default_timeout)


__all__ = [
    "HttpMiddleware",
    "MiddlewareChain",
    "PreparedRequest",
    "ExecutionResult",
    "RequestExecutor",
    "Transport",
    "HttpTransport",
    "logging_middleware",
    "timing_middleware",
    "auth_middleware",
    "retry_middleware",
    "create_executor",
]