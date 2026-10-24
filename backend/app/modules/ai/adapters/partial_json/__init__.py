"""Partial JSON Parser for Streaming Tool Inputs.

Ported from OpenCode's partial-json.ts.
Parses incomplete JSON incrementally as it arrives in tool call streams.
"""

from __future__ import annotations

import json
import logging
from dataclasses import dataclass
from typing import Any, Optional

logger = logging.getLogger(__name__)


@dataclass
class PartialJSONOptions:
    """Options for partial JSON parsing."""

    # Maximum depth to prevent stack overflow
    max_depth: int = 100

    # Whether to allow trailing commas
    allow_trailing_commas: bool = True

    # Whether to allow unquoted keys
    allow_unquoted_keys: bool = False

    # Whether to emit partial results
    emit_partial: bool = True


class PartialJSONParser:
    """Incremental JSON parser for streaming tool inputs."""

    def __init__(self, options: Optional[PartialJSONOptions] = None) -> None:
        self.options = options or PartialJSONOptions()
        self._buffer = ""
        self._depth = 0
        self._in_string = False
        self._escape_next = False
        self._string_char = None  # ' or "
        self._stack: list[str] = []  # Track object/array nesting

    def feed(self, chunk: str) -> list[dict[str, Any]]:
        """Feed a chunk of JSON and return any complete objects."""
        self._buffer += chunk
        return self._parse()

    def _parse(self) -> list[dict[str, Any]]:
        results = []
        i = 0

        while i < len(self._buffer):
            char = self._buffer[i]

            if self._in_string:
                if self._escape_next:
                    self._escape_next = False
                elif char == "\\":
                    self._escape_next = True
                elif char == self._string_char:
                    self._in_string = False
            else:
                if char in ('"', "'"):
                    self._in_string = True
                    self._string_char = char
                elif char in ("{", "["):
                    self._stack.append(char)
                    self._depth += 1
                    if self._depth > self.options.max_depth:
                        raise ValueError("Max depth exceeded")
                elif char in ("}", "]"):
                    if not self._stack:
                        raise ValueError(f"Unexpected closing {char}")
                    expected = "{" if char == "}" else "["
                    if self._stack[-1] != expected:
                        raise ValueError(f"Mismatched brackets: expected {expected}, got {char}")
                    self._stack.pop()
                    self._depth -= 1

                    # Check if we completed a top-level object
                    if self._depth == 0:
                        # Extract the complete JSON
                        complete = self._buffer[:i + 1]
                        self._buffer = self._buffer[i + 1:]
                        i = -1  # Will be incremented to 0

                        try:
                            parsed = json.loads(complete)
                            if isinstance(parsed, dict):
                                results.append(parsed)
                        except json.JSONDecodeError:
                            # Try to fix common issues
                            fixed = self._fix_json(complete)
                            if fixed:
                                results.append(fixed)
                elif char == "," and self.options.allow_trailing_commas:
                    # Check for trailing comma
                    pass

            i += 1

        return results

    def _fix_json(self, text: str) -> Optional[dict]:
        """Try to fix common JSON issues."""
        # Remove trailing commas
        if self.options.allow_trailing_commas:
            text = text.replace(",}", "}").replace(",]", "]")

        # Try parsing
        try:
            return json.loads(text)
        except json.JSONDecodeError:
            pass

        # Try wrapping in object if it's a bare value
        try:
            return json.loads("{" + text + "}")
        except json.JSONDecodeError:
            pass

        return None

    def get_partial(self) -> Optional[dict]:
        """Get the current partial parse state."""
        if not self._buffer.strip():
            return None

        # Try to parse what we have
        try:
            return json.loads(self._buffer)
        except json.JSONDecodeError:
            pass

        # Try fixing
        return self._fix_json(self._buffer)

    def reset(self) -> None:
        """Reset parser state."""
        self._buffer = ""
        self._depth = 0
        self._in_string = False
        self._escape_next = False
        self._string_char = None
        self._stack = []


def parse_partial_json(chunk: str, parser: Optional[PartialJSONParser] = None) -> tuple[Optional[PartialJSONParser], list[dict]]:
    """Parse a chunk of partial JSON.

    Returns the parser (for continued parsing) and any complete objects.
    """
    if parser is None:
        parser = PartialJSONParser()

    results = parser.feed(chunk)
    return parser, results


def try_parse_complete(text: str) -> Optional[dict]:
    """Try to parse a complete JSON object, with fixes."""
    parser = PartialJSONParser()
    results = parser.feed(text)
    if results:
        return results[0]
    return parser.get_partial()


# Streaming tool input parser
class StreamingToolInputParser:
    """Parse tool input as it streams in."""

    def __init__(self) -> None:
        self._parsers: dict[str, PartialJSONParser] = {}

    def feed(self, tool_call_id: str, chunk: str) -> Optional[dict]:
        """Feed a chunk for a specific tool call."""
        if tool_call_id not in self._parsers:
            self._parsers[tool_call_id] = PartialJSONParser()

        parser = self._parsers[tool_call_id]
        results = parser.feed(chunk)

        if results:
            # Clean up completed parser
            del self._parsers[tool_call_id]
            return results[0]

        return None

    def get_partial(self, tool_call_id: str) -> Optional[dict]:
        """Get current partial state for a tool call."""
        parser = self._parsers.get(tool_call_id)
        if parser:
            return parser.get_partial()
        return None

    def complete(self, tool_call_id: str) -> Optional[dict]:
        """Mark tool call as complete and get final result."""
        parser = self._parsers.pop(tool_call_id, None)
        if parser:
            return parser.get_partial()
        return None


__all__ = [
    "PartialJSONOptions",
    "PartialJSONParser",
    "parse_partial_json",
    "try_parse_complete",
    "StreamingToolInputParser",
]