"""Generation/Await Pattern for Async Operations.

Ported from OpenCode's generation.ts.
Handles long-running async operations (video generation, simulations, etc.)
with start/poll/resume semantics.
"""

from __future__ import annotations

import asyncio
import logging
import uuid
from abc import ABC, abstractmethod
from collections.abc import AsyncGenerator, Awaitable, Callable
from dataclasses import dataclass, field
from datetime import datetime
from enum import Enum
from typing import Any, Generic, Optional, TypeVar, Union

logger = logging.getLogger(__name__)

T = TypeVar("T")  # Response type
R = TypeVar("R")  # Request type


class GenerationStatus(str, Enum):
    """Status of a generation."""

    PENDING = "pending"
    RUNNING = "running"
    COMPLETED = "completed"
    FAILED = "failed"
    CANCELLED = "cancelled"


@dataclass
class GenerationOptions:
    """Options for awaiting a generation."""

    poll_interval: float = 5.0  # seconds
    max_poll_attempts: Optional[int] = None
    timeout: Optional[float] = None  # total timeout in seconds
    on_progress: Optional[Callable[[dict], Awaitable[None]]] = None


@dataclass
class Poll:
    """Poll result for checking generation status."""

    status: GenerationStatus
    progress: Optional[float] = None  # 0.0 - 1.0
    message: Optional[str] = None
    data: Optional[dict] = None


@dataclass
class Snapshot(Generic[T]):
    """Snapshot of generation state."""

    generation_id: str
    status: GenerationStatus
    request: Any
    result: Optional[T] = None
    error: Optional[str] = None
    progress: Optional[float] = None
    started_at: datetime = field(default_factory=datetime.utcnow)
    updated_at: datetime = field(default_factory=datetime.utcnow)
    completed_at: Optional[datetime] = None
    metadata: dict[str, Any] = field(default_factory=dict)


class Generation(Generic[T]):
    """Represents an in-progress generation."""

    def __init__(
        self,
        generation_id: str,
        request: R,
        poll_fn: Callable[[str], Awaitable[Poll]],
        result_fn: Callable[[str], Awaitable[T]],
        cancel_fn: Optional[Callable[[str], Awaitable[None]]] = None,
    ) -> None:
        self.generation_id = generation_id
        self.request = request
        self._poll_fn = poll_fn
        self._result_fn = result_fn
        self._cancel_fn = cancel_fn
        self._completed = False
        self._result: Optional[T] = None
        self._error: Optional[str] = None

    async def await_result(self, options: Optional[GenerationOptions] = None) -> T:
        """Wait for generation to complete and return result."""
        opts = options or GenerationOptions()
        start_time = asyncio.get_event_loop().time()

        while True:
            # Check timeout
            if opts.timeout and (asyncio.get_event_loop().time() - start_time) > opts.timeout:
                raise TimeoutError(f"Generation {self.generation_id} timed out")

            poll = await self._poll_fn(self.generation_id)

            if opts.on_progress:
                await opts.on_progress({
                    "generation_id": self.generation_id,
                    "status": poll.status.value,
                    "progress": poll.progress,
                    "message": poll.message,
                })

            if poll.status == GenerationStatus.COMPLETED:
                self._completed = True
                self._result = await self._result_fn(self.generation_id)
                return self._result

            if poll.status == GenerationStatus.FAILED:
                self._completed = True
                self._error = poll.message or "Generation failed"
                raise RuntimeError(f"Generation failed: {self._error}")

            if poll.status == GenerationStatus.CANCELLED:
                self._completed = True
                self._error = "Generation cancelled"
                raise RuntimeError("Generation cancelled")

            # Check max attempts
            if opts.max_poll_attempts:
                # We'd track attempt count in practice
                pass

            await asyncio.sleep(opts.poll_interval)

    async def cancel(self) -> None:
        """Cancel the generation."""
        if self._cancel_fn:
            await self._cancel_fn(self.generation_id)
        self._completed = True
        self._error = "Cancelled"

    @property
    def is_completed(self) -> bool:
        return self._completed

    @property
    def result(self) -> Optional[T]:
        return self._result

    @property
    def error(self) -> Optional[str]:
        return self._error


# ---------------------------------------------------------------------------
# Generation Client (manages multiple generations)
# ---------------------------------------------------------------------------

class GenerationClient(Generic[R, T]):
    """Client for managing async generations."""

    def __init__(
        self,
        start_fn: Callable[[R], Awaitable[Generation[T]]],
        get_snapshot_fn: Callable[[str], Awaitable[Snapshot[T]]],
        list_fn: Callable[[], Awaitable[list[Snapshot[T]]]],
    ) -> None:
        self._start_fn = start_fn
        self._get_snapshot_fn = get_snapshot_fn
        self._list_fn = list_fn

    async def start(self, request: R) -> Generation[T]:
        """Start a new generation."""
        return await self._start_fn(request)

    async def get_snapshot(self, generation_id: str) -> Snapshot[T]:
        """Get generation snapshot."""
        return await self._get_snapshot_fn(generation_id)

    async def list_generations(self) -> list[Snapshot[T]]:
        """List all generations."""
        return await self._list_fn()

    async def resume(self, generation_id: str) -> Generation[T]:
        """Resume waiting for a generation."""
        snapshot = await self.get_snapshot(generation_id)

        if snapshot.status in (GenerationStatus.COMPLETED, GenerationStatus.FAILED, GenerationStatus.CANCELLED):
            # Already finished, create a completed generation
            gen = Generation(
                generation_id=generation_id,
                request=snapshot.request,
                poll_fn=lambda _: asyncio.sleep(0) or Poll(status=snapshot.status),
                result_fn=lambda _: snapshot.result,
            )
            gen._completed = True
            gen._result = snapshot.result
            gen._error = snapshot.error
            return gen

        # Create generation with poll/result from stored functions
        # This would need access to the underlying poll/result functions
        # For now, we'll use a simplified approach
        return Generation(
            generation_id=generation_id,
            request=snapshot.request,
            poll_fn=lambda gid: self._poll_from_snapshot(gid),
            result_fn=lambda gid: self._result_from_snapshot(gid),
        )

    async def _poll_from_snapshot(self, generation_id: str) -> Poll:
        snapshot = await self.get_snapshot(generation_id)
        return Poll(status=snapshot.status, progress=snapshot.progress, message=snapshot.error)

    async def _result_from_snapshot(self, generation_id: str) -> T:
        snapshot = await self.get_snapshot(generation_id)
        if snapshot.result is None:
            raise RuntimeError(f"Generation {generation_id} has no result")
        return snapshot.result


# ---------------------------------------------------------------------------
# In-Memory Generation Store (for testing/simple use)
# ---------------------------------------------------------------------------

class InMemoryGenerationStore(Generic[R, T]):
    """In-memory store for generations."""

    def __init__(self) -> None:
        self._generations: dict[str, Snapshot[T]] = {}

    def create_generation(self, request: R) -> str:
        """Create a new generation entry."""
        gen_id = str(uuid.uuid4())
        snapshot = Snapshot(
            generation_id=gen_id,
            status=GenerationStatus.PENDING,
            request=request,
        )
        self._generations[gen_id] = snapshot
        return gen_id

    def update_status(
        self,
        generation_id: str,
        status: GenerationStatus,
        progress: Optional[float] = None,
        message: Optional[str] = None,
        result: Optional[T] = None,
        error: Optional[str] = None,
    ) -> None:
        if generation_id not in self._generations:
            raise KeyError(f"Generation {generation_id} not found")

        snapshot = self._generations[generation_id]
        snapshot.status = status
        snapshot.updated_at = datetime.utcnow()

        if progress is not None:
            snapshot.progress = progress
        if message is not None:
            snapshot.metadata["message"] = message
        if result is not None:
            snapshot.result = result
            snapshot.completed_at = datetime.utcnow()
        if error is not None:
            snapshot.error = error
            snapshot.completed_at = datetime.utcnow()

    def get_snapshot(self, generation_id: str) -> Snapshot[T]:
        if generation_id not in self._generations:
            raise KeyError(f"Generation {generation_id} not found")
        return self._generations[generation_id]

    def list_generations(self) -> list[Snapshot[T]]:
        return list(self._generations.values())


def create_in_memory_generation_client(
    execute_fn: Callable[[R], Awaitable[T]],
    store: Optional[InMemoryGenerationStore[R, T]] = None,
) -> GenerationClient[R, T]:
    """Create a generation client backed by in-memory store with executor."""
    store = store or InMemoryGenerationStore()

    async def start_fn(request: R) -> Generation[T]:
        gen_id = store.create_generation(request)

        async def poll_fn(gid: str) -> Poll:
            snapshot = store.get_snapshot(gid)
            return Poll(status=snapshot.status, progress=snapshot.progress, message=snapshot.metadata.get("message"))

        async def result_fn(gid: str) -> T:
            snapshot = store.get_snapshot(gid)
            if snapshot.result is None:
                raise RuntimeError(f"No result for {gid}")
            return snapshot.result

        async def cancel_fn(gid: str) -> None:
            store.update_status(gid, GenerationStatus.CANCELLED)

        # Execute in background
        async def execute():
            try:
                store.update_status(gen_id, GenerationStatus.RUNNING)
                result = await execute_fn(request)
                store.update_status(gen_id, GenerationStatus.COMPLETED, progress=1.0, result=result)
            except Exception as e:
                logger.error(f"Generation {gen_id} failed: {e}")
                store.update_status(gen_id, GenerationStatus.FAILED, error=str(e))

        asyncio.create_task(execute())

        return Generation(
            generation_id=gen_id,
            request=request,
            poll_fn=poll_fn,
            result_fn=result_fn,
            cancel_fn=cancel_fn,
        )

    async def get_snapshot_fn(gid: str) -> Snapshot[T]:
        return store.get_snapshot(gid)

    async def list_fn() -> list[Snapshot[T]]:
        return store.list_generations()

    return GenerationClient(start_fn, get_snapshot_fn, list_fn)


# ---------------------------------------------------------------------------
# Route-based Generation (for media routes)
# ---------------------------------------------------------------------------

class Route(Generic[R, T]):
    """Route for a generation operation."""

    def __init__(
        self,
        id: str,
        kind: str,  # "stream", "queued", "inline"
        start: Optional[Callable[[R], Awaitable[Generation[T]]]] = None,
        poll: Optional[Callable[[str], Awaitable[Poll]]] = None,
        result: Optional[Callable[[str], Awaitable[T]]] = None,
        generate: Optional[Callable[[R], Awaitable[T]]] = None,
        stream: Optional[Callable[[R], AsyncGenerator[Any, None]]] = None,
    ) -> None:
        self.id = id
        self.kind = kind
        self._start = start
        self._poll = poll
        self._result = result
        self._generate = generate
        self._stream = stream

    async def start(self, request: R) -> Generation[T]:
        if not self._start:
            raise NotImplementedError(f"Route {self.id} does not support start")
        return await self._start(request)

    async def poll(self, generation_id: str) -> Poll:
        if not self._poll:
            raise NotImplementedError(f"Route {self.id} does not support poll")
        return await self._poll(generation_id)

    async def result(self, generation_id: str) -> T:
        if not self._result:
            raise NotImplementedError(f"Route {self.id} does not support result")
        return await self._result(generation_id)

    async def generate(self, request: R) -> T:
        if self._generate:
            return await self._generate(request)
        # Fallback: start and await
        gen = await self.start(request)
        return await gen.await_result()

    async def stream(self, request: R) -> AsyncGenerator[Any, None]:
        if self._stream:
            async for chunk in self._stream(request):
                yield chunk
        else:
            raise NotImplementedError(f"Route {self.id} does not support stream")


def make_media_route(
    id: str,
    provider: str,
    executor: Callable[[dict], Awaitable[dict]],
) -> Route:
    """Create a route for media generation (image/video)."""

    async def start(request: dict) -> Generation:
        gen_id = str(uuid.uuid4())
        # Submit to provider
        response = await executor({
            **request,
            "async": True,
        })
        # Provider returns generation ID
        provider_gen_id = response.get("id") or response.get("generation_id")

        async def poll_fn(gid: str) -> Poll:
            status_resp = await executor({"generation_id": provider_gen_id, "action": "status"})
            status = status_resp.get("status", "pending")
            return Poll(
                status=GenerationStatus(status),
                progress=status_resp.get("progress"),
                message=status_resp.get("message"),
            )

        async def result_fn(gid: str) -> dict:
            result_resp = await executor({"generation_id": provider_gen_id, "action": "result"})
            return result_resp

        async def cancel_fn(gid: str) -> None:
            await executor({"generation_id": provider_gen_id, "action": "cancel"})

        return Generation(
            generation_id=gen_id,
            request=request,
            poll_fn=poll_fn,
            result_fn=result_fn,
            cancel_fn=cancel_fn,
        )

    return Route(
        id=id,
        kind="queued",
        start=start,
    )


__all__ = [
    "GenerationStatus",
    "GenerationOptions",
    "Poll",
    "Snapshot",
    "Generation",
    "GenerationClient",
    "InMemoryGenerationStore",
    "create_in_memory_generation_client",
    "Route",
    "make_media_route",
]