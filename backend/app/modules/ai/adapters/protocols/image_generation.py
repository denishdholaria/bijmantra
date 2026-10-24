"""Image Generation Protocols.

Ported from OpenCode's image generation protocols.
Supports: OpenAI DALL-E, GPT-Image, Azure, Bedrock, Vertex, Replicate, Fal, etc.
"""

from __future__ import annotations

import json
import logging
from typing import Any, Optional

from app.modules.ai.adapters.protocols.base import (
    PreparedRequest,
    Protocol,
    ProtocolOptions,
    StreamChunk,
)
from app.modules.ai.adapters.media import Asset, GenerationOptions
from app.modules.ai.services.provider_types import LLMConfig

logger = logging.getLogger(__name__)


class ImageGenerationOptions(ProtocolOptions):
    """Image generation options."""

    prompt: str = ""
    model: str = ""
    n: int = 1
    size: str = "1024x1024"
    quality: str = "standard"  # standard, hd
    style: str = "vivid"  # vivid, natural
    response_format: str = "url"  # url, b64_json
    background: Optional[str] = None  # transparent, opaque, auto
    moderation: Optional[str] = None  # low, auto
    seed: Optional[int] = None


class OpenAIImageProtocol(Protocol[ImageGenerationOptions]):
    """OpenAI DALL-E / GPT-Image generation protocol."""

    DEFAULT_BASE_URL = "https://api.openai.com/v1"
    PROTOCOL_NAME = "openai-images"

    def __init__(self, base_url: Optional[str] = None) -> None:
        super().__init__(base_url)
        self.default_model = "dall-e-3"

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        headers = {"Content-Type": "application/json"}
        if api_key:
            headers["Authorization"] = f"Bearer {api_key}"
        headers.update(extra)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: ImageGenerationOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        # Extract prompt from messages (last user message)
        prompt = options.prompt
        if not prompt and messages:
            for msg in reversed(messages):
                if msg["role"] == "user":
                    prompt = msg["content"]
                    break

        body: dict[str, Any] = {
            "model": model or self.default_model,
            "prompt": prompt,
            "n": options.n,
            "size": options.size,
            "quality": options.quality,
            "style": options.style,
            "response_format": options.response_format,
        }

        if options.background:
            body["background"] = options.background
        if options.moderation:
            body["moderation"] = options.moderation
        if options.seed is not None:
            body["seed"] = options.seed

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/images/generations",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: ImageGenerationOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        # Image generation doesn't typically stream
        return self.prepare_request(model, messages, config, options, auth_headers)

    def parse_response(self, data: dict[str, Any]) -> list[Asset]:
        """Parse image generation response into Assets."""
        from app.modules.ai.adapters.media import asset_base64, asset_url

        assets = []
        for item in data.get("data", []):
            if "b64_json" in item:
                assets.append(asset_base64(item["b64_json"], "image/png"))
            elif "url" in item:
                assets.append(asset_url(item["url"]))
        return assets

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        # Image generation typically doesn't stream
        return None


class AzureImageProtocol(OpenAIImageProtocol):
    """Azure OpenAI image generation protocol."""

    PROTOCOL_NAME = "azure-images"

    def __init__(
        self,
        resource_name: str,
        api_version: str = "2024-02-01",
        base_url: Optional[str] = None,
    ) -> None:
        super().__init__(base_url)
        self.resource_name = resource_name
        self.api_version = api_version

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: ImageGenerationOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        request = super().prepare_request(model, messages, config, options, auth_headers)
        request.url = f"https://{self.resource_name}.openai.azure.com/openai/deployments/{model}/images/generations?api-version={self.api_version}"
        return request


class BedrockImageProtocol(Protocol[ImageGenerationOptions]):
    """AWS Bedrock image generation (Titan Image Generator)."""

    PROTOCOL_NAME = "bedrock-images"

    def __init__(self, region: str = "us-east-1") -> None:
        super().__init__(f"https://bedrock-runtime.{region}.amazonaws.com")

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        headers = {"Content-Type": "application/json"}
        headers.update(extra)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: ImageGenerationOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        prompt = options.prompt
        if not prompt and messages:
            for msg in reversed(messages):
                if msg["role"] == "user":
                    prompt = msg["content"]
                    break

        # Titan Image Generator format
        body = {
            "taskType": "TEXT_IMAGE",
            "textToImageParams": {"text": prompt},
            "imageGenerationConfig": {
                "numberOfImages": options.n,
                "quality": options.quality,
                "height": int(options.size.split("x")[1]),
                "width": int(options.size.split("x")[0]),
                "cfgScale": 8.0,
            },
        }

        if options.seed is not None:
            body["imageGenerationConfig"]["seed"] = options.seed

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/model/{model}/invoke",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: ImageGenerationOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        return self.prepare_request(model, messages, config, options, auth_headers)

    def parse_response(self, data: dict[str, Any]) -> list[Asset]:
        from app.modules.ai.adapters.media import asset_base64

        assets = []
        for img_data in data.get("images", []):
            assets.append(asset_base64(img_data, "image/png"))
        return assets

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        return None


class VertexImageProtocol(Protocol[ImageGenerationOptions]):
    """Google Vertex AI image generation (Imagen)."""

    PROTOCOL_NAME = "vertex-images"

    def __init__(self, project_id: str, location: str = "us-central1") -> None:
        super().__init__(f"https://{location}-aiplatform.googleapis.com/v1/projects/{project_id}/locations/{location}/publishers/google/models")

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        headers = {"Content-Type": "application/json"}
        headers.update(extra)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: ImageGenerationOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        prompt = options.prompt
        if not prompt and messages:
            for msg in reversed(messages):
                if msg["role"] == "user":
                    prompt = msg["content"]
                    break

        body = {
            "instances": [{"prompt": prompt}],
            "parameters": {
                "sampleCount": options.n,
                "aspectRatio": self._size_to_aspect_ratio(options.size),
            },
        }

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/{model}:predict",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: ImageGenerationOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        return self.prepare_request(model, messages, config, options, auth_headers)

    def _size_to_aspect_ratio(self, size: str) -> str:
        w, h = map(int, size.split("x"))
        if w == h:
            return "1:1"
        elif w > h:
            return "16:9" if w / h > 1.5 else "4:3"
        else:
            return "9:16" if h / w > 1.5 else "3:4"

    def parse_response(self, data: dict[str, Any]) -> list[Asset]:
        from app.modules.ai.adapters.media import asset_base64

        assets = []
        for pred in data.get("predictions", []):
            if "bytesBase64Encoded" in pred:
                assets.append(asset_base64(pred["bytesBase64Encoded"], "image/png"))
        return assets

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        return None


class ReplicateImageProtocol(Protocol[ImageGenerationOptions]):
    """Replicate image generation (SDXL, Flux, etc.)."""

    PROTOCOL_NAME = "replicate-images"

    def __init__(self) -> None:
        super().__init__("https://api.replicate.com/v1")

    def build_auth_headers(self, api_key: Optional[str], **extra: str) -> dict[str, str]:
        headers = {"Content-Type": "application/json"}
        if api_key:
            headers["Authorization"] = f"Bearer {api_key}"
        headers.update(extra)
        return headers

    def prepare_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: ImageGenerationOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        prompt = options.prompt
        if not prompt and messages:
            for msg in reversed(messages):
                if msg["role"] == "user":
                    prompt = msg["content"]
                    break

        body = {
            "input": {
                "prompt": prompt,
                "width": int(options.size.split("x")[0]),
                "height": int(options.size.split("x")[1]),
                "num_outputs": options.n,
            }
        }

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/models/{model}/predictions",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: ImageGenerationOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        return self.prepare_request(model, messages, config, options, auth_headers)

    def parse_response(self, data: dict[str, Any]) -> list[Asset]:
        from app.modules.ai.adapters.media import asset_url

        assets = []
        output = data.get("output", [])
        if isinstance(output, list):
            for url in output:
                assets.append(asset_url(url))
        elif isinstance(output, str):
            assets.append(asset_url(output))
        return assets

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        return None


# Factory functions
def create_openai_image_protocol(model: str = "dall-e-3") -> OpenAIImageProtocol:
    """Create OpenAI image protocol."""
    return OpenAIImageProtocol()


def create_azure_image_protocol(resource_name: str, api_version: str = "2024-02-01") -> AzureImageProtocol:
    """Create Azure image protocol."""
    return AzureImageProtocol(resource_name, api_version)


def create_bedrock_image_protocol(region: str = "us-east-1") -> BedrockImageProtocol:
    """Create Bedrock image protocol."""
    return BedrockImageProtocol(region)


def create_vertex_image_protocol(project_id: str, location: str = "us-central1") -> VertexImageProtocol:
    """Create Vertex AI image protocol."""
    return VertexImageProtocol(project_id, location)


def create_replicate_image_protocol() -> ReplicateImageProtocol:
    """Create Replicate image protocol."""
    return ReplicateImageProtocol()


__all__ = [
    "ImageGenerationOptions",
    "OpenAIImageProtocol",
    "AzureImageProtocol",
    "BedrockImageProtocol",
    "VertexImageProtocol",
    "ReplicateImageProtocol",
    "create_openai_image_protocol",
    "create_azure_image_protocol",
    "create_bedrock_image_protocol",
    "create_vertex_image_protocol",
    "create_replicate_image_protocol",
]