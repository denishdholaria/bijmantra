"""MCP (Model Context Protocol) Server Integration.

Ported from OpenCode's client/mcp.ts. Implements both:
- MCP Client: Connect to external MCP servers
- MCP Server: Expose BijMantra tools via MCP

Enables:
- Tool discovery from external sources (databases, instruments, APIs)
- Exposing BijMantra scientific tools to other MCP clients
- Standardized tool calling across ecosystems
"""

from __future__ import annotations

import json
import logging
import uuid
from collections.abc import Awaitable, Callable
from dataclasses import dataclass, field
from typing import Any, Optional

import websockets
from websockets.server import WebSocketServerProtocol

logger = logging.getLogger(__name__)

PROTOCOL_VERSION = "2025-11-25"
SESSION_ID_META_KEY = "ai.opencode/sessionID"


# ---------------------------------------------------------------------------
# MCP Types
# ---------------------------------------------------------------------------

@dataclass
class MCPTool:
    """MCP tool definition."""

    name: str
    description: str = ""
    input_schema: dict[str, Any] = field(default_factory=lambda: {"type": "object", "properties": {}})


@dataclass
class MCPToolCall:
    """MCP tool call request."""

    name: str
    arguments: dict[str, Any] = field(default_factory=dict)


@dataclass
class MCPToolResult:
    """MCP tool call result."""

    content: list[dict[str, Any]] = field(default_factory=list)
    is_error: bool = False


@dataclass
class MCPInitializeParams:
    protocol_version: str = PROTOCOL_VERSION
    capabilities: dict[str, Any] = field(default_factory=dict)
    client_info: dict[str, str] = field(default_factory=dict)


@dataclass
class MCPInitializeResult:
    protocol_version: str = PROTOCOL_VERSION
    capabilities: dict[str, Any] = field(default_factory=lambda: {"tools": {}})
    server_info: dict[str, str] = field(default_factory=lambda: {"name": "bijmantra", "version": "1.0.0"})


# ---------------------------------------------------------------------------
# MCP Server
# ---------------------------------------------------------------------------

MCPToolHandler = Callable[[dict[str, Any], Optional[str]], Awaitable[MCPToolResult]]


class MCPServer:
    """MCP Server exposing tools via WebSocket."""

    def __init__(
        self,
        name: str = "bijmantra",
        version: str = "1.0.0",
        tools: Optional[dict[str, MCPToolHandler]] = None,
    ) -> None:
        self.name = name
        self.version = version
        self.tools = tools or {}
        self._tool_definitions: dict[str, MCPTool] = {}
        self._sessions: dict[str, WebSocketServerProtocol] = {}

    def register_tool(
        self,
        name: str,
        description: str,
        input_schema: dict[str, Any],
        handler: MCPToolHandler,
    ) -> None:
        """Register a tool."""
        self._tool_definitions[name] = MCPTool(name=name, description=description, input_schema=input_schema)
        self.tools[name] = handler

    def register_tool_from_function(
        self,
        name: str,
        description: str,
        func: Callable[..., Awaitable[Any]],
    ) -> None:
        """Register tool from async function (infers schema)."""
        import inspect
        from app.modules.ai.adapters.tools import ToolSchema

        sig = inspect.signature(func)
        hints = {k: v.annotation for k, v in sig.parameters.items() if k != "session_id"}

        schema = ToolSchema.from_function(func)

        async def handler(args: dict[str, Any], session_id: Optional[str]) -> MCPToolResult:
            try:
                # Pass session_id if function accepts it
                if "session_id" in sig.parameters:
                    result = await func(**args, session_id=session_id)
                else:
                    result = await func(**args)

                # Convert result to MCP format
                if isinstance(result, dict) and "content" in result:
                    return MCPToolResult(**result)
                return MCPToolResult(content=[{"type": "text", "text": str(result)}])
            except Exception as e:
                logger.error(f"Tool {name} failed: {e}")
                return MCPToolResult(
                    content=[{"type": "text", "text": str(e)}],
                    is_error=True,
                )

        self.register_tool(name, description, schema.to_json_schema(), handler)

    async def handle_connection(self, websocket: WebSocketServerProtocol) -> None:
        """Handle incoming MCP connection."""
        session_id = str(uuid.uuid4())[:8]
        self._sessions[session_id] = websocket
        logger.info(f"MCP session {session_id} connected")

        try:
            async for message in websocket:
                await self._handle_message(websocket, message, session_id)
        except websockets.exceptions.ConnectionClosed:
            pass
        finally:
            self._sessions.pop(session_id, None)
            logger.info(f"MCP session {session_id} disconnected")

    async def _handle_message(
        self,
        websocket: WebSocketServerProtocol,
        message: str,
        session_id: str,
    ) -> None:
        try:
            data = json.loads(message)
        except json.JSONDecodeError:
            await self._send_error(websocket, None, -32700, "Parse error")
            return

        # JSON-RPC 2.0
        msg_id = data.get("id")
        method = data.get("method")
        params = data.get("params", {})

        if method is None:
            await self._send_error(websocket, msg_id, -32600, "Invalid request")
            return

        try:
            if method == "initialize":
                result = await self._handle_initialize(params)
            elif method == "ping":
                result = {}
            elif method == "tools/list":
                result = await self._handle_tools_list()
            elif method == "tools/call":
                result = await self._handle_tool_call(params, session_id)
            else:
                await self._send_error(websocket, msg_id, -32601, f"Method not found: {method}")
                return

            await self._send_result(websocket, msg_id, result)

        except Exception as e:
            logger.error(f"MCP error handling {method}: {e}")
            await self._send_error(websocket, msg_id, -32603, f"Internal error: {e}")

    async def _handle_initialize(self, params: dict) -> dict:
        return MCPInitializeResult()._asdict()

    async def _handle_tools_list(self) -> dict:
        return {
            "tools": [
                {"name": name, "description": tool.description, "inputSchema": tool.input_schema}
                for name, tool in self._tool_definitions.items()
            ]
        }

    async def _handle_tool_call(self, params: dict, session_id: str) -> dict:
        name = params.get("name")
        arguments = params.get("arguments", {})

        handler = self.tools.get(name)
        if not handler:
            return {
                "error": {"code": -32602, "message": f"Unknown tool: {name}"}
            }

        result = await handler(arguments, session_id)
        return {"result": {"content": result.content, "isError": result.is_error}}

    async def _send_result(self, websocket: WebSocketServerProtocol, msg_id: Any, result: Any) -> None:
        await websocket.send(json.dumps({"jsonrpc": "2.0", "id": msg_id, "result": result}))

    async def _send_error(self, websocket: WebSocketServerProtocol, msg_id: Any, code: int, message: str) -> None:
        await websocket.send(json.dumps({"jsonrpc": "2.0", "id": msg_id, "error": {"code": code, "message": message}}))

    async def start(self, host: str = "localhost", port: int = 4097) -> None:
        """Start MCP server."""
        logger.info(f"Starting MCP server on {host}:{port}")
        async with websockets.serve(self.handle_connection, host, port):
            await asyncio.Future()  # Run forever


# ---------------------------------------------------------------------------
# MCP Client
# ---------------------------------------------------------------------------

@dataclass
class MCPClientOptions:
    url: str  # ws://host:port
    name: str
    directory: Optional[str] = None
    headers: dict[str, str] = field(default_factory=dict)
    tools: list[MCPTool] = field(default_factory=list)  # Tools to expose to server


class MCPClientConnection:
    """MCP client connection to a server."""

    def __init__(self, options: MCPClientOptions) -> None:
        self.options = options
        self.websocket: Optional[websockets.WebSocketClientProtocol] = None
        self._pending: dict[Any, asyncio.Future] = {}
        self._session_id: Optional[str] = None
        self._initialized = False

    async def connect(self) -> None:
        """Connect to MCP server."""
        self.websocket = await websockets.connect(
            self.options.url,
            extra_headers=self.options.headers,
        )

        # Start message handler
        asyncio.create_task(self._handle_messages())

        # Initialize
        await self._send_request("initialize", MCPInitializeParams(
            client_info={"name": self.options.name, "version": "1.0.0"},
        ))
        self._initialized = True

    async def _handle_messages(self) -> None:
        try:
            async for message in self.websocket:
                data = json.loads(message)
                msg_id = data.get("id")

                if msg_id in self._pending:
                    future = self._pending.pop(msg_id)
                    if "error" in data:
                        future.set_exception(Exception(data["error"]["message"]))
                    else:
                        future.set_result(data["result"])
                elif "method" in data:
                    # Server request (e.g., tools/call if we expose tools)
                    await self._handle_server_request(data)
        except websockets.exceptions.ConnectionClosed:
            pass

    async def _handle_server_request(self, data: dict) -> None:
        method = data.get("method")
        params = data.get("params", {})
        msg_id = data.get("id")

        if method == "tools/call":
            # Find tool in our exposed tools
            tool_name = params.get("name")
            tool = next((t for t in self.options.tools if t.name == tool_name), None)
            if tool:
                # We'd need handler registry for exposed tools
                result = MCPToolResult(content=[{"type": "text", "text": "Not implemented"}])
            else:
                result = MCPToolResult(content=[{"type": "text", "text": f"Unknown tool: {tool_name}"}], is_error=True)

            await self.websocket.send(json.dumps({
                "jsonrpc": "2.0",
                "id": msg_id,
                "result": {"content": result.content, "isError": result.is_error},
            }))

    async def _send_request(self, method: str, params: Any) -> Any:
        if not self.websocket:
            raise RuntimeError("Not connected")

        msg_id = str(uuid.uuid4())
        future = asyncio.Future()
        self._pending[msg_id] = future

        await self.websocket.send(json.dumps({
            "jsonrpc": "2.0",
            "id": msg_id,
            "method": method,
            "params": params,
        }))

        return await future

    async def list_tools(self) -> list[MCPTool]:
        """List tools from server."""
        result = await self._send_request("tools/list", {})
        return [MCPTool(**t) for t in result.get("tools", [])]

    async def call_tool(self, name: str, arguments: dict[str, Any]) -> MCPToolResult:
        """Call a tool on the server."""
        result = await self._send_request("tools/call", {"name": name, "arguments": arguments})
        return MCPToolResult(**result)

    async def close(self) -> None:
        if self.websocket:
            await self.websocket.close()


# ---------------------------------------------------------------------------
# BijMantra Tool Registration Helpers
# ---------------------------------------------------------------------------

def create_bijmantra_mcp_server() -> MCPServer:
    """Create MCP server with BijMantra scientific tools."""
    server = MCPServer(name="bijmantra", version="1.0.0")

    # Register scientific tools
    # These would be implemented with actual functionality
    async def simulate_molecular_dynamics(args: dict, session_id: Optional[str]) -> MCPToolResult:
        # Placeholder for actual simulation
        return MCPToolResult(content=[{"type": "text", "text": f"Simulated MD for {args.get('system', 'unknown')}"}])

    async def analyze_trajectory(args: dict, session_id: Optional[str]) -> MCPToolResult:
        return MCPToolResult(content=[{"type": "text", "text": f"Analyzed trajectory {args.get('trajectory_id', 'unknown')}"}])

    async def query_database(args: dict, session_id: Optional[str]) -> MCPToolResult:
        return MCPToolResult(content=[{"type": "text", "text": f"Queried database: {args.get('query', 'unknown')}"}])

    async def generate_plot(args: dict, session_id: Optional[str]) -> MCPToolResult:
        return MCPToolResult(content=[{"type": "text", "text": f"Generated plot: {args.get('plot_type', 'unknown')}"}])

    server.register_tool_from_function(
        "simulate_molecular_dynamics",
        "Run molecular dynamics simulation",
        simulate_molecular_dynamics,
    )
    server.register_tool_from_function(
        "analyze_trajectory",
        "Analyze MD trajectory",
        analyze_trajectory,
    )
    server.register_tool_from_function(
        "query_database",
        "Query scientific database",
        query_database,
    )
    server.register_tool_from_function(
        "generate_plot",
        "Generate scientific plot",
        generate_plot,
    )

    return server


# ---------------------------------------------------------------------------
# Integration with Tool System
# ---------------------------------------------------------------------------

def mcp_tools_to_tool_definitions(mcp_tools: list[MCPTool]) -> dict[str, Any]:
    """Convert MCP tools to internal ToolDefinition format."""
    from app.modules.ai.adapters.tools import Tool, ToolSchema

    tools = {}
    for mcp_tool in mcp_tools:
        # Convert MCP inputSchema to ToolSchema
        # This is simplified - would need full JSON Schema -> ToolSchema conversion
        tools[mcp_tool.name] = Tool.make(
            name=mcp_tool.name,
            description=mcp_tool.description,
            parameters=ToolSchema(schema=mcp_tool.input_schema),
            success=ToolSchema(schema={"type": "object"}),
        )
    return tools


def tool_definitions_to_mcp_tools(tools: dict[str, Any]) -> list[MCPTool]:
    """Convert internal ToolDefinition to MCP tools."""
    return [
        MCPTool(name=name, description=tool.description, input_schema=tool.parameters.to_json_schema())
        for name, tool in tools.items()
    ]


# Import asyncio for server
import asyncio


__all__ = [
    "MCPTool",
    "MCPToolCall",
    "MCPToolResult",
    "MCPInitializeParams",
    "MCPInitializeResult",
    "MCPServer",
    "MCPClientOptions",
    "MCPClientConnection",
    "create_bijmantra_mcp_server",
    "mcp_tools_to_tool_definitions",
    "tool_definitions_to_mcp_tools",
]