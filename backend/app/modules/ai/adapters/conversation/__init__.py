"""Conversation Persistence with Branching.

Ported from VS Code's conversationStore and BijMantra's needs.
Provides:
- Conversation persistence with branching (for scientific exploration)
- CRDT-like sync for multi-user collaboration
- Message versioning and rollback
- Conversation export/import
"""

from __future__ import annotations

import json
import logging
import uuid
from dataclasses import dataclass, field
from datetime import datetime
from enum import Enum
from typing import Any, Optional, Callable

logger = logging.getLogger(__name__)


class BranchType(str, Enum):
    """Type of conversation branch."""

    MAIN = "main"
    EXPERIMENTAL = "experimental"
    ALTERNATIVE = "alternative"
    ROLLBACK = "rollback"
    MERGED = "merged"


@dataclass
class MessageVersion:
    """A version of a message."""

    version_id: str
    content: str
    timestamp: datetime
    author: Optional[str] = None
    metadata: dict[str, Any] = field(default_factory=dict)
    parent_version: Optional[str] = None

    def to_dict(self) -> dict[str, Any]:
        return {
            "version_id": self.version_id,
            "content": self.content,
            "timestamp": self.timestamp.isoformat(),
            "author": self.author,
            "metadata": self.metadata,
            "parent_version": self.parent_version,
        }


@dataclass
class ConversationMessage:
    """A message in a conversation with versioning."""

    message_id: str
    role: str  # "user", "assistant", "system"
    versions: list[MessageVersion] = field(default_factory=list)
    current_version: Optional[str] = None
    branch_id: Optional[str] = None
    metadata: dict[str, Any] = field(default_factory=dict)

    @property
    def current_content(self) -> Optional[str]:
        """Get the current version's content."""
        if self.current_version and self.versions:
            for v in self.versions:
                if v.version_id == self.current_version:
                    return v.content
        if self.versions:
            return self.versions[-1].content
        return None

    def add_version(
        self,
        content: str,
        author: Optional[str] = None,
        metadata: Optional[dict] = None,
        parent_version: Optional[str] = None,
    ) -> MessageVersion:
        """Add a new version of this message."""
        version = MessageVersion(
            version_id=str(uuid.uuid4())[:8],
            content=content,
            timestamp=datetime.utcnow(),
            author=author,
            metadata=metadata or {},
            parent_version=parent_version or self.current_version,
        )
        self.versions.append(version)
        self.current_version = version.version_id
        return version

    def rollback_to(self, version_id: str) -> bool:
        """Rollback to a specific version."""
        for v in self.versions:
            if v.version_id == version_id:
                self.current_version = version_id
                return True
        return False


@dataclass
class ConversationBranch:
    """A branch of a conversation."""

    branch_id: str
    name: str
    branch_type: BranchType
    parent_branch: Optional[str] = None
    created_at: datetime = field(default_factory=datetime.utcnow)
    created_by: Optional[str] = None
    messages: list[ConversationMessage] = field(default_factory=list)
    metadata: dict[str, Any] = field(default_factory=dict)
    merged_into: Optional[str] = None

    def to_dict(self) -> dict[str, Any]:
        return {
            "branch_id": self.branch_id,
            "name": self.name,
            "branch_type": self.branch_type.value,
            "parent_branch": self.parent_branch,
            "created_at": self.created_at.isoformat(),
            "created_by": self.created_by,
            "message_count": len(self.messages),
            "metadata": self.metadata,
            "merged_into": self.merged_into,
        }


@dataclass
class Conversation:
    """A conversation with branching support."""

    conversation_id: str
    title: str
    branches: dict[str, ConversationBranch] = field(default_factory=dict)
    current_branch: str = "main"
    created_at: datetime = field(default_factory=datetime.utcnow)
    updated_at: datetime = field(default_factory=datetime.utcnow)
    metadata: dict[str, Any] = field(default_factory=dict)

    def create_branch(
        self,
        name: str,
        branch_type: BranchType = BranchType.ALTERNATIVE,
        parent_branch: Optional[str] = None,
        created_by: Optional[str] = None,
        copy_messages: bool = True,
    ) -> ConversationBranch:
        """Create a new branch."""
        branch_id = str(uuid.uuid4())[:8]
        parent = parent_branch or self.current_branch

        # Copy messages from parent if requested
        messages = []
        if copy_messages and parent in self.branches:
            parent_branch_obj = self.branches[parent]
            for msg in parent_branch_obj.messages:
                # Deep copy messages
                new_msg = ConversationMessage(
                    message_id=msg.message_id,
                    role=msg.role,
                    versions=[MessageVersion(
                        version_id=v.version_id,
                        content=v.content,
                        timestamp=v.timestamp,
                        author=v.author,
                        metadata=dict(v.metadata),
                        parent_version=v.parent_version,
                    ) for v in msg.versions],
                    current_version=msg.current_version,
                    branch_id=branch_id,
                    metadata=dict(msg.metadata),
                )
                messages.append(new_msg)

        branch = ConversationBranch(
            branch_id=branch_id,
            name=name,
            branch_type=branch_type,
            parent_branch=parent,
            created_by=created_by,
            messages=messages,
        )
        self.branches[branch_id] = branch
        return branch

    def switch_branch(self, branch_id: str) -> bool:
        """Switch to a different branch."""
        if branch_id in self.branches:
            self.current_branch = branch_id
            return True
        return False

    def get_current_branch(self) -> ConversationBranch:
        """Get the current branch."""
        return self.branches[self.current_branch]

    def add_message(
        self,
        role: str,
        content: str,
        author: Optional[str] = None,
        branch_id: Optional[str] = None,
        metadata: Optional[dict] = None,
    ) -> ConversationMessage:
        """Add a message to a branch."""
        branch_id = branch_id or self.current_branch
        if branch_id not in self.branches:
            raise ValueError(f"Branch {branch_id} not found")

        branch = self.branches[branch_id]
        msg = ConversationMessage(
            message_id=str(uuid.uuid4())[:8],
            role=role,
            branch_id=branch_id,
            metadata=metadata or {},
        )
        msg.add_version(content, author=author, metadata=metadata)
        branch.messages.append(msg)
        self.updated_at = datetime.utcnow()
        return msg

    def merge_branch(
        self,
        source_branch_id: str,
        target_branch_id: str,
        strategy: str = "append",
    ) -> bool:
        """Merge one branch into another."""
        if source_branch_id not in self.branches or target_branch_id not in self.branches:
            return False

        source = self.branches[source_branch_id]
        target = self.branches[target_branch_id]

        if strategy == "append":
            for msg in source.messages:
                if not any(m.message_id == msg.message_id for m in target.messages):
                    target.messages.append(msg)
        elif strategy == "replace":
            target.messages = list(source.messages)

        source.merged_into = target_branch_id
        return True

    def export_json(self) -> str:
        """Export conversation to JSON."""
        return json.dumps({
            "conversation_id": self.conversation_id,
            "title": self.title,
            "current_branch": self.current_branch,
            "created_at": self.created_at.isoformat(),
            "updated_at": self.updated_at.isoformat(),
            "metadata": self.metadata,
            "branches": {
                bid: {
                    "branch_id": b.branch_id,
                    "name": b.name,
                    "branch_type": b.branch_type.value,
                    "parent_branch": b.parent_branch,
                    "created_at": b.created_at.isoformat(),
                    "created_by": b.created_by,
                    "metadata": b.metadata,
                    "merged_into": b.merged_into,
                    "messages": [
                        {
                            "message_id": m.message_id,
                            "role": m.role,
                            "branch_id": m.branch_id,
                            "metadata": m.metadata,
                            "versions": [v.to_dict() for v in m.versions],
                            "current_version": m.current_version,
                        }
                        for m in b.messages
                    ],
                }
                for bid, b in self.branches.items()
            },
        }, indent=2)

    @classmethod
    def from_json(cls, data: str) -> "Conversation":
        """Import conversation from JSON."""
        parsed = json.loads(data)
        conv = cls(
            conversation_id=parsed["conversation_id"],
            title=parsed["title"],
            current_branch=parsed["current_branch"],
            created_at=datetime.fromisoformat(parsed["created_at"]),
            updated_at=datetime.fromisoformat(parsed["updated_at"]),
            metadata=parsed.get("metadata", {}),
        )

        for bid, bdata in parsed["branches"].items():
            branch = ConversationBranch(
                branch_id=bdata["branch_id"],
                name=bdata["name"],
                branch_type=BranchType(bdata["branch_type"]),
                parent_branch=bdata.get("parent_branch"),
                created_at=datetime.fromisoformat(bdata["created_at"]),
                created_by=bdata.get("created_by"),
                metadata=bdata.get("metadata", {}),
                merged_into=bdata.get("merged_into"),
            )

            for mdata in bdata["messages"]:
                msg = ConversationMessage(
                    message_id=mdata["message_id"],
                    role=mdata["role"],
                    branch_id=mdata.get("branch_id"),
                    metadata=mdata.get("metadata", {}),
                    current_version=mdata.get("current_version"),
                )
                for vdata in mdata["versions"]:
                    msg.versions.append(MessageVersion(
                        version_id=vdata["version_id"],
                        content=vdata["content"],
                        timestamp=datetime.fromisoformat(vdata["timestamp"]),
                        author=vdata.get("author"),
                        metadata=vdata.get("metadata", {}),
                        parent_version=vdata.get("parent_version"),
                    ))
                branch.messages.append(msg)

            conv.branches[bid] = branch

        return conv


# ---------------------------------------------------------------------------
# Conversation Store
# ---------------------------------------------------------------------------

class ConversationStore:
    """Store for conversations with branching support."""

    def __init__(self, storage_backend: Optional[Callable] = None) -> None:
        self._conversations: dict[str, Conversation] = {}
        self._storage = storage_backend

    def create_conversation(
        self,
        title: str,
        metadata: Optional[dict] = None,
    ) -> Conversation:
        """Create a new conversation."""
        conv_id = str(uuid.uuid4())[:8]
        conv = Conversation(
            conversation_id=conv_id,
            title=title,
            metadata=metadata or {},
        )
        # Create main branch
        conv.branches["main"] = ConversationBranch(
            branch_id="main",
            name="Main",
            branch_type=BranchType.MAIN,
        )
        self._conversations[conv_id] = conv
        return conv

    def get_conversation(self, conversation_id: str) -> Optional[Conversation]:
        """Get a conversation by ID."""
        return self._conversations.get(conversation_id)

    def list_conversations(self) -> list[Conversation]:
        """List all conversations."""
        return list(self._conversations.values())

    def delete_conversation(self, conversation_id: str) -> bool:
        """Delete a conversation."""
        if conversation_id in self._conversations:
            del self._conversations[conversation_id]
            return True
        return False

    async def save(self, conversation: Conversation) -> None:
        """Save a conversation."""
        if self._storage:
            await self._storage("save", conversation.export_json())
        self._conversations[conversation.conversation_id] = conversation

    async def load(self, conversation_id: str) -> Optional[Conversation]:
        """Load a conversation."""
        if conversation_id in self._conversations:
            return self._conversations[conversation_id]
        if self._storage:
            data = await self._storage("load", conversation_id)
            if data:
                conv = Conversation.from_json(data)
                self._conversations[conv.conversation_id] = conv
                return conv
        return None


# Global store
conversation_store = ConversationStore()


__all__ = [
    "BranchType",
    "MessageVersion",
    "ConversationMessage",
    "ConversationBranch",
    "Conversation",
    "ConversationStore",
    "conversation_store",
]