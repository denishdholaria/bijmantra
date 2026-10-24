"""Type-Safe Tool System.

Ported from OpenCode's Tool.make + ToolRuntime.dispatch.
Provides:
- Schema-first tool definitions with automatic JSON Schema generation
- Typed execute handlers with Effect-style error handling
- Automatic decode/encode/project pipeline
- Unified dispatch that produces LLMEvents

Usage:
    from app.modules.ai.adapters.tools import Tool, ToolRuntime, ToolSchema

    # Typed tool with Pydantic-like schema
    get_weather = Tool.make(
        description="Get current weather",
        parameters=ToolSchema.object(city=ToolSchema.string()),
        success=ToolSchema.object(temperature=ToolSchema.number()),
        execute=lambda params, ctx: ToolResult.success({"temperature": 22})
    )

    # Dispatch tool calls from LLM
    result = await ToolRuntime.dispatch(tools, tool_call_part)
"""

from __future__ import annotations

import asyncio
import json
import logging
from abc import ABC, abstractmethod
from collections.abc import Callable, Awaitable
from dataclasses import dataclass, field
from typing import Any, Generic, Literal, Optional, TypeVar, Union, get_type_hints
from typing_extensions import Self

from app.modules.ai.adapters.events import (
    LLMEvent,
    LLMEventFactory,
    LLMEventGuards,
    ToolCall,
    ToolResult as EventToolResult,
    ToolError,
    ToolInputStart,
    ToolInputDelta,
    ToolInputEnd,
)
from app.modules.ai.services.provider_types import LLMProvider

logger = logging.getLogger(__name__)

# ---------------------------------------------------------------------------
# JSON Schema Generation (simplified - replace with Pydantic/jsonschema in prod)
# ---------------------------------------------------------------------------

class JSONSchemaBuilder:
    """Build JSON Schema from Python types."""

    @staticmethod
    def from_type_hints(hints: dict[str, Any], required: list[str] | None = None) -> dict[str, Any]:
        properties = {}
        for name, hint in hints.items():
            properties[name] = JSONSchemaBuilder._type_to_schema(hint)

        schema = {"type": "object", "properties": properties}
        if required:
            schema["required"] = required
        return schema

    @staticmethod
    def _type_to_schema(hint: Any) -> dict[str, Any]:
        from typing import get_origin, get_args, Optional, Union

        origin = get_origin(hint)
        args = get_args(hint)

        if hint is str:
            return {"type": "string"}
        if hint is int:
            return {"type": "integer"}
        if hint is float:
            return {"type": "number"}
        if hint is bool:
            return {"type": "boolean"}
        if hint is type(None):
            return {"type": "null"}

        if origin is list or origin is list:
            return {"type": "array", "items": JSONSchemaBuilder._type_to_schema(args[0]) if args else {}}
        if origin is dict:
            return {"type": "object", "additionalProperties": JSONSchemaBuilder._type_to_schema(args[1]) if len(args) > 1 else {}}
        if origin is Union or origin is Optional:
            # Handle Optional[T] = Union[T, None]
            non_none = [a for a in args if a is not type(None)]
            if len(non_none) == 1:
                schema = JSONSchemaBuilder._type_to_schema(non_none[0])
                schema["nullable"] = True
                return schema
            return {"anyOf": [JSONSchemaBuilder._type_to_schema(a) for a in args]}

        # Default to object for unknown types
        return {"type": "object"}


# ---------------------------------------------------------------------------
# Tool Schema Definition
# ---------------------------------------------------------------------------

@dataclass
class ToolSchema:
    """Tool parameter/result schema with JSON Schema generation."""

    schema: dict[str, Any]
    python_type: Any = None

    @classmethod
    def object(cls, **fields: "ToolSchema") -> "ToolSchema":
        properties = {name: field.schema for name, field in fields.items()}
        required = list(fields.keys())
        return cls(schema={"type": "object", "properties": properties, "required": required})

    @classmethod
    def string(cls, description: str = "") -> "ToolSchema":
        return cls(schema={"type": "string", "description": description})

    @classmethod
    def number(cls, description: str = "") -> "ToolSchema":
        return cls(schema={"type": "number", "description": description})

    @classmethod
    def integer(cls, description: str = "") -> "ToolSchema":
        return cls(schema={"type": "integer", "description": description})

    @classmethod
    def boolean(cls, description: str = "") -> "ToolSchema":
        return cls(schema={"type": "boolean", "description": description})

    @classmethod
    def array(cls, items: "ToolSchema", description: str = "") -> "ToolSchema":
        return cls(schema={"type": "array", "items": items.schema, "description": description})

    @classmethod
    def from_function(cls, func: Callable) -> "ToolSchema":
        """Generate schema from function signature."""
        hints = get_type_hints(func)
        # Skip context parameter
        params = {k: v for k, v in hints.items() if k not in ("context", "ctx", "return")}
        return cls(schema=JSONSchemaBuilder.from_type_hints(params), python_type=func)

    def to_json_schema(self) -> dict[str, Any]:
        return self.schema


# ---------------------------------------------------------------------------
# Tool Result Types
# ---------------------------------------------------------------------------

@dataclass
class ToolSuccess:
    """Successful tool result."""

    value: Any
    structured: Any = None  # For structured output projection

    @classmethod
    def make(cls, value: Any, structured: Any = None) -> "ToolResultValue":
        return ToolResultValue(type="success", value=value, structured=structured)


@dataclass
class ToolFailure:
    """Tool execution failure."""

    message: str
    error: Exception | None = None

    @classmethod
    def make(cls, message: str, error: Exception | None = None) -> "ToolResultValue":
        return ToolResultValue(type="error", message=message, error=error)


@dataclass
class ToolResultValue:
    """Discriminated union of tool result."""

    type: Literal["success", "error"]
    value: Any = None
    structured: Any = None
    message: str = ""
    error: Exception | None = None

    @property
    def is_success(self) -> bool:
        return self.type == "success"

    @property
    def is_error(self) -> bool:
        return self.type == "error"


# ---------------------------------------------------------------------------
# Tool Definition
# ---------------------------------------------------------------------------

P = TypeVar("P")
S = TypeVar("S")

@dataclass
class ToolExecuteContext:
    """Context passed to tool execute handler."""

    id: str
    name: str
    namespace: str | None = None


class ToolDefinition(Generic[P, S]):
    """A type-safe LLM tool with schema and optional execute handler."""

    def __init__(
        self,
        name: str,
        description: str,
        parameters: ToolSchema,
        success: ToolSchema,
        execute: Callable[[P, ToolExecuteContext | None], Awaitable[ToolResultValue]] | None = None,
        to_model_output: Callable[[P, S], list[dict]] | None = None,
        to_structured_output: Callable[[S], Any] | None = None,
    ) -> None:
        self.name = name
        self.description = description
        self.parameters = parameters
        self.success = success
        self.execute = execute
        self.to_model_output = to_model_output
        self.to_structured_output = to_structured_output

        # Memoized definition for provider
        self._definition = {
            "name": name,
            "description": description,
            "inputSchema": parameters.to_json_schema(),
            "outputSchema": success.to_json_schema(),
        }

    @property
    def definition(self) -> dict[str, Any]:
        return self._definition

    def to_provider_format(self) -> dict[str, Any]:
        """Format for provider tool calling (OpenAI, Anthropic, etc.)."""
        return self._definition


class Tool:
    """Tool factory and registry."""

    @staticmethod
    def make(
        name: str,
        description: str,
        parameters: ToolSchema,
        success: ToolSchema,
        execute: Callable[[P, ToolExecuteContext | None], Awaitable[ToolResultValue]] | None = None,
        to_model_output: Callable[[P, S], list[dict]] | None = None,
        to_structured_output: Callable[[S], Any] | None = None,
    ) -> ToolDefinition[P, S]:
        """Create a typed tool."""
        return ToolDefinition(
            name=name,
            description=description,
            parameters=parameters,
            success=success,
            execute=execute,
            to_model_output=to_model_output,
            to_structured_output=to_structured_output,
        )

    @staticmethod
    def from_function(
        name: str,
        description: str,
        func: Callable[..., Awaitable[Any]],
        success_schema: ToolSchema | None = None,
    ) -> ToolDefinition:
        """Create tool from async function (infers parameter schema)."""
        hints = get_type_hints(func)
        params = {k: v for k, v in hints.items() if k not in ("context", "ctx", "return")}
        parameters = ToolSchema.from_function(func)

        # If no success schema provided, infer from return type
        if success_schema is None:
            return_type = hints.get("return", Any)
            if hasattr(return_type, "__origin__") and return_type.__origin__ is ToolResultValue:
                # Extract success type from ToolResultValue[Success]
                success_schema = ToolSchema(schema={})  # Would need more sophisticated handling
            else:
                success_schema = ToolSchema(schema={"type": "object"})

        async def execute(params: dict, context: ToolExecuteContext | None) -> ToolResultValue:
            try:
                result = await func(**params, context=context)
                return ToolSuccess.make(result)
            except Exception as e:
                return ToolFailure.make(str(e), e)

        return ToolDefinition(
            name=name,
            description=description,
            parameters=parameters,
            success=success_schema or ToolSchema(schema={"type": "object"}),
            execute=execute,
        )

    @staticmethod
    def to_definitions(tools: dict[str, ToolDefinition]) -> list[dict]:
        """Convert tool registry to provider format."""
        return [tool.definition for tool in tools.values()]


# ---------------------------------------------------------------------------
# Tool Runtime (dispatch)
# ---------------------------------------------------------------------------

class ToolExecutionError(Exception):
    """Tool execution failure that should be mapped to tool error event."""

    def __init__(self, message: str, error: Exception | None = None):
        super().__init__(message)
        self.message = message
        self.error = error


@dataclass
class DispatchResult:
    """Result of tool dispatch."""

    result: ToolResultValue
    output: Any = None
    events: list[LLMEvent] = field(default_factory=list)


class ToolRuntime:
    """Execute tool calls and produce LLMEvents."""

    @staticmethod
    async def dispatch(
        tools: dict[str, ToolDefinition],
        call: ToolCall,
    ) -> DispatchResult:
        """Execute a single tool call and return events."""
        name = call.name
        namespace = call.namespace
        full_name = f"{namespace}.{name}" if namespace else name

        tool = tools.get(full_name) or tools.get(name)
        if not tool:
            error_result = ToolFailure.make(f'No tool named "{full_name}" is currently available.')
            return ToolRuntime._make_error_result(call, error_result, f'No tool named "{full_name}"')

        if not tool.execute:
            error_result = ToolFailure.make(f'Tool has no execute handler: {full_name}')
            return ToolRuntime._make_error_result(call, error_result, f'Tool has no execute handler: {full_name}')

        # Emit tool input start
        events = [LLMEventFactory.tool_input_start(
            id=call.id,
            name=call.name,
            namespace=call.namespace,
            provider_executed=call.provider_executed,
            provider_metadata=call.provider_metadata,
        )]

        try:
            # Execute with decoding
            # In a full implementation, we'd decode call.input against tool.parameters.schema
            decoded_input = call.input

            # Handle both sync and async execute handlers
            execute_result = tool.execute(decoded_input, ToolExecuteContext(
                id=call.id,
                name=call.name,
                namespace=call.namespace,
            ))
            if asyncio.iscoroutine(execute_result):
                result = await execute_result
            else:
                result = execute_result

            # Encode result
            if result.is_success:
                # Project to model output
                if tool.to_model_output:
                    output = tool.to_model_output(decoded_input, result.value)
                elif tool.to_structured_output:
                    output = tool.to_structured_output(result.value)
                else:
                    output = [{"type": "text", "text": str(result.value)}]

                # Emit tool result event
                events.append(LLMEventFactory.tool_result(
                    id=call.id,
                    name=call.name,
                    namespace=call.namespace,
                    result={"type": "success", "value": result.value},
                    output=output,
                    provider_executed=call.provider_executed,
                    provider_metadata=call.provider_metadata,
                ))

                return DispatchResult(result=result, output=output, events=events)

            else:
                # Emit tool error event
                events.append(LLMEventFactory.tool_error(
                    id=call.id,
                    name=call.name,
                    namespace=call.namespace,
                    message=result.message,
                    error=result.error,
                    provider_metadata=call.provider_metadata,
                ))
                return DispatchResult(result=result, events=events)

        except Exception as e:
            logger.error(f"Tool {full_name} execution failed: {e}")
            error_result = ToolFailure.make(str(e), e)
            events.append(LLMEventFactory.tool_error(
                id=call.id,
                name=call.name,
                namespace=call.namespace,
                message=str(e),
                error=e,
                provider_metadata=call.provider_metadata,
            ))
            return DispatchResult(result=error_result, events=events)

    @staticmethod
    def _make_error_result(call: ToolCall, result: ToolResultValue, message: str) -> DispatchResult:
        return DispatchResult(
            result=result,
            events=[LLMEventFactory.tool_error(
                id=call.id,
                name=call.name,
                namespace=call.namespace,
                message=message,
                provider_metadata=call.provider_metadata,
            )]
        )

    @staticmethod
    async def dispatch_batch(
        tools: dict[str, ToolDefinition],
        calls: list[ToolCall],
    ) -> list[DispatchResult]:
        """Execute multiple tool calls concurrently."""
        import asyncio
        return await asyncio.gather(*[ToolRuntime.dispatch(tools, call) for call in calls])


# ---------------------------------------------------------------------------
# Example Tools
# ---------------------------------------------------------------------------

def create_example_tools() -> dict[str, ToolDefinition]:
    """Create example tools for testing."""

    async def get_weather(params: dict, context: ToolExecuteContext | None) -> ToolResultValue:
        city = params.get("city", "unknown")
        return ToolSuccess.make(
            value=f"Weather in {city}: Sunny, 22°C",
            structured={"city": city, "temperature": 22, "condition": "sunny"}
        )

    async def calculate(params: dict, context: ToolExecuteContext | None) -> ToolResultValue:
        expression = params.get("expression", "0")
        try:
            result = eval(expression, {"__builtins__": {}}, {})
            return ToolSuccess.make(value=result, structured={"result": result})
        except Exception as e:
            return ToolFailure.make(f"Calculation error: {e}", e)

    return {
        "get_weather": Tool.make(
            name="get_weather",
            description="Get current weather for a city",
            parameters=ToolSchema.object(city=ToolSchema.string(description="City name")),
            success=ToolSchema.object(
                temperature=ToolSchema.number(),
                condition=ToolSchema.string(),
            ),
            execute=get_weather,
            to_model_output=lambda params, result: [{"type": "text", "text": result}],
        ),
        "calculate": Tool.make(
            name="calculate",
            description="Evaluate a mathematical expression",
            parameters=ToolSchema.object(expression=ToolSchema.string(description="Math expression")),
            success=ToolSchema.object(result=ToolSchema.number()),
            execute=calculate,
        ),
    }


__all__ = [
    "ToolSchema",
    "ToolDefinition",
    "Tool",
    "ToolExecuteContext",
    "ToolResultValue",
    "ToolSuccess",
    "ToolFailure",
    "DispatchResult",
    "ToolRuntime",
    "create_example_tools",
]