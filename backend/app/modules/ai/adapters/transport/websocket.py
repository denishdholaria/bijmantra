"""WebSocket Transport for Real-time Streaming.

Ported from OpenCode's route/transport/websocket.ts and websocket-channel.ts.
Enables real-time bidirectional communication for streaming and MCP.
"""

from __future__ import annotations

import asyncio
import json
import logging
import uuid
from abc import ABC, abstractmethod
from collections.abc import AsyncGenerator, Awaitable, Callable
from dataclasses import dataclass, field
from typing import Any, Optional
from urllib.parse import urlparse

import websockets
from websockets.client import WebSocketClientProtocol
from websockets.server import WebSocketServerProtocol

logger = logging.getLogger(__name__)


# ---------------------------------------------------------------------------
# WebSocket Framing
# ---------------------------------------------------------------------------

class WebSocketFrame:
    """WebSocket frame types."""

    TEXT = "text"
    BINARY = "binary"
    CLOSE = "close"
    PING = "ping"
    PONG = "pong"


@dataclass
class WebSocketMessage:
    """Parsed WebSocket message."""

    type: str
    data: Any
    raw: bytes


class WebSocketFraming:
    """Handle WebSocket message framing."""

    @staticmethod
    def parse_frame(data: bytes) -> WebSocketMessage:
        """Parse incoming WebSocket frame."""
        try:
            text = data.decode("utf-8")
            parsed = json.loads(text)
            return WebSocketMessage(type=WebSocketFrame.TEXT, data=parsed, raw=data)
        except (UnicodeDecodeError, json.JSONDecodeError):
            return WebSocketMessage(type=WebSocketFrame.BINARY, data=data, raw=data)

    @staticmethod
    def serialize_frame(message: Any) -> bytes:
        """Serialize message to WebSocket frame."""
        if isinstance(message, (dict, list)):
            return json.dumps(message).encode("utf-8")
        elif isinstance(message, str):
            return message.encode("utf-8")
        elif isinstance(message, bytes):
            return message
        else:
            return json.dumps(message).encode("utf-8")


# ---------------------------------------------------------------------------
# WebSocket Channel Executor
# ---------------------------------------------------------------------------

class WebSocketChannelExecutor:
    """Execute requests over WebSocket channels."""

    def __init__(
        self,
        url: str,
        headers: Optional[dict[str, str]] = None,
        protocols: Optional[list[str]] = None,
    ) -> None:
        self.url = url
        self.headers = headers or {}
        self.protocols = protocols
        self._websocket: Optional[WebSocketClientProtocol] = None
        self._connected = False
        self._receive_queue: asyncio.Queue = asyncio.Queue()
        self._send_task: Optional[asyncio.Task] = None
        self._recv_task: Optional[asyncio.Task] = None
        self._closed = False

    async def connect(self) -> None:
        """Establish WebSocket connection."""
        if self._connected:
            return

        self._websocket = await websockets.connect(
            self.url,
            extra_headers=self.headers,
            subprotocols=self.protocols,
        )
        self._connected = True
        self._closed = False

        # Start receive loop
        self._recv_task = asyncio.create_task(self._receive_loop())

    async def _receive_loop(self) -> None:
        """Background task to receive messages."""
        try:
            async for message in self._websocket:
                if self._closed:
                    break
                parsed = WebSocketFraming.parse_frame(
                    message if isinstance(message, bytes) else message.encode()
                )
                await self._receive_queue.put(parsed)
        except websockets.exceptions.ConnectionClosed:
            pass
        except Exception as e:
            logger.error(f"WebSocket receive error: {e}")

    async def send(self, data: Any) -> None:
        """Send data over WebSocket."""
        if not self._connected or self._closed:
            raise RuntimeError("WebSocket not connected")

        frame = WebSocketFraming.serialize_frame(data)
        await self._websocket.send(frame)

    async def receive(self) -> WebSocketMessage:
        """Receive next message."""
        if not self._connected:
            raise RuntimeError("WebSocket not connected")

        return await self._receive_queue.get()

    async def close(self) -> None:
        """Close WebSocket connection."""
        self._closed = True
        if self._recv_task:
            self._recv_task.cancel()
            try:
                await self._recv_task
            except asyncio.CancelledError:
                pass
        if self._websocket:
            await self._websocket.close()
        self._connected = False

    @property
    def is_connected(self) -> bool:
        return self._connected and not self._closed


# ---------------------------------------------------------------------------
# WebSocket Transport
# ---------------------------------------------------------------------------

@dataclass
class WebSocketPreparedRequest:
    """Prepared WebSocket request."""

    url: str
    headers: dict[str, str]
    protocols: Optional[list[str]] = None
    initial_message: Optional[dict] = None


class WebSocketTransport:
    """WebSocket transport for streaming requests."""

    def __init__(
        self,
        executor_factory: Callable[[], Awaitable[WebSocketChannelExecutor]],
    ) -> None:
        self.executor_factory = executor_factory

    async def prepare(self, request: WebSocketPreparedRequest) -> WebSocketChannelExecutor:
        """Prepare WebSocket connection."""
        executor = await self.executor_factory()
        # Configure with request details
        executor.url = request.url
        executor.headers = request.headers
        executor.protocols = request.protocols
        await executor.connect()

        # Send initial message if provided
        if request.initial_message:
            await executor.send(request.initial_message)

        return executor

    async def execute(
        self,
        prepared: WebSocketChannelExecutor,
        request: Any,
    ) -> AsyncGenerator[Any, None]:
        """Execute streaming request over WebSocket."""
        try:
            while True:
                message = await prepared.receive()
                yield message.data
        except asyncio.CancelledError:
            raise
        except Exception as e:
            logger.error(f"WebSocket execution error: {e}")
            raise

    async def stream(
        self,
        prepared: WebSocketChannelExecutor,
        request: Any,
    ) -> AsyncGenerator[bytes, None]:
        """Stream raw bytes from WebSocket."""
        try:
            while True:
                message = await prepared.receive()
                if message.type == WebSocketFrame.BINARY:
                    yield message.raw
                elif message.type == WebSocketFrame.TEXT:
                    yield message.raw
        except asyncio.CancelledError:
            raise
        except Exception as e:
            logger.error(f"WebSocket stream error: {e}")
            raise


# ---------------------------------------------------------------------------
# WebSocket Server (for MCP)
# ---------------------------------------------------------------------------

class WebSocketServer:
    """WebSocket server for handling incoming connections."""

    def __init__(
        self,
        host: str = "localhost",
        port: int = 4097,
        handler: Optional[Callable[[WebSocketServerProtocol], Awaitable[None]]] = None,
    ) -> None:
        self.host = host
        self.port = port
        self.handler = handler
        self._server: Optional[websockets.WebSocketServer] = None
        self._connections: set[WebSocketServerProtocol] = set()

    async def start(self) -> None:
        """Start WebSocket server."""
        self._server = await websockets.serve(
            self._handle_connection,
            self.host,
            self.port,
        )
        logger.info(f"WebSocket server started on {self.host}:{self.port}")

    async def _handle_connection(self, websocket: WebSocketServerProtocol) -> None:
        """Handle incoming WebSocket connection."""
        self._connections.add(websocket)
        logger.info(f"New WebSocket connection: {websocket.remote_address}")

        try:
            if self.handler:
                await self.handler(websocket)
            else:
                # Default echo handler
                async for message in websocket:
                    await websocket.send(message)
        except websockets.exceptions.ConnectionClosed:
            pass
        except Exception as e:
            logger.error(f"WebSocket connection error: {e}")
        finally:
            self._connections.discard(websocket)

    async def stop(self) -> None:
        """Stop WebSocket server."""
        if self._server:
            self._server.close()
            await self._server.wait_closed()
        # Close all connections
        for ws in self._connections:
            await ws.close()
        self._connections.clear()

    async def broadcast(self, message: Any) -> None:
        """Broadcast message to all connected clients."""
        frame = WebSocketFraming.serialize_frame(message)
        for ws in self._connections:
            try:
                await ws.send(frame)
            except Exception:
                pass


# ---------------------------------------------------------------------------
# Factory Functions
# ---------------------------------------------------------------------------

def create_websocket_executor(
    url: str,
    headers: Optional[dict[str, str]] = None,
    protocols: Optional[list[str]] = None,
) -> WebSocketChannelExecutor:
    """Create WebSocket channel executor."""
    return WebSocketChannelExecutor(url, headers, protocols)


def create_websocket_transport(
    url: str,
    headers: Optional[dict[str, str]] = None,
    protocols: Optional[list[str]] = None,
) -> WebSocketTransport:
    """Create WebSocket transport."""

    async def factory() -> WebSocketChannelExecutor:
        return create_websocket_executor(url, headers, protocols)

    return WebSocketTransport(factory)


def create_websocket_server(
    host: str = "localhost",
    port: int = 4097,
    handler: Optional[Callable[[WebSocketServerProtocol], Awaitable[None]]] = None,
) -> WebSocketServer:
    """Create WebSocket server."""
    return WebSocketServer(host, port, handler)


__all__ = [
    "WebSocketFrame",
    "WebSocketMessage",
    "WebSocketFraming",
    "WebSocketChannelExecutor",
    "WebSocketPreparedRequest",
    "WebSocketTransport",
    "WebSocketServer",
    "create_websocket_executor",
    "create_websocket_transport",
    "create_websocket_server",
]