"""Video Generation Protocols.

Ported from OpenCode's protocols/runway-video.ts, fal-video.ts, google-video.ts, xai-video.ts.
Supports: Runway Gen-2/Gen-3, Fal Video, Google Veo, XAI Video.
"""

from __future__ import annotations

import json
import logging
from dataclasses import dataclass, field
from typing import Any, Optional

from app.modules.ai.adapters.protocols.base import (
    PreparedRequest,
    Protocol,
    ProtocolOptions,
    StreamChunk,
)
from app.modules.ai.adapters.media import Asset
from app.modules.ai.services.provider_types import LLMConfig

logger = logging.getLogger(__name__)


# ---------------------------------------------------------------------------
# Common Options
# ---------------------------------------------------------------------------

@dataclass
class VideoGenerationOptions(ProtocolOptions):
    """Common video generation options."""

    prompt: str = ""
    model: str = ""
    duration_seconds: float = 5.0
    fps: int = 24
    width: int = 1024
    height: int = 576
    aspect_ratio: str = "16:9"
    seed: Optional[int] = None
    negative_prompt: Optional[str] = None
    camera_control: Optional[dict] = None
    motion_bucket_id: Optional[int] = None
    style: Optional[str] = None


# ---------------------------------------------------------------------------
# Runway Video Protocol
# ---------------------------------------------------------------------------

@dataclass
class RunwayVideoOptions(VideoGenerationOptions):
    """Runway-specific options."""

    # Gen-2 / Gen-3 specific
    interpolate: bool = False
    upscale: bool = False
    watermark: bool = True


class RunwayVideoProtocol(Protocol[RunwayVideoOptions]):
    """Runway Video Generation Protocol (Gen-2, Gen-3)."""

    DEFAULT_BASE_URL = "https://api.runwayml.com/v1"
    PROTOCOL_NAME = "runway-video"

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
        options: RunwayVideoOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        prompt = options.prompt
        if not prompt and messages:
            for msg in reversed(messages):
                if msg["role"] == "user":
                    prompt = msg["content"]
                    break

        body: dict[str, Any] = {
            "model": model or "gen3a_turbo",
            "prompt_text": prompt,
            "duration": int(options.duration_seconds),
            "ratio": options.aspect_ratio,
        }

        if options.seed is not None:
            body["seed"] = options.seed
        if options.negative_prompt:
            body["negative_prompt"] = options.negative_prompt
        if options.camera_control:
            body["camera_control"] = options.camera_control
        if options.motion_bucket_id is not None:
            body["motion_bucket_id"] = options.motion_bucket_id
        if options.style:
            body["style"] = options.style
        if options.interpolate:
            body["interpolate"] = options.interpolate
        if options.upscale:
            body["upscale"] = options.upscale
        if not options.watermark:
            body["watermark"] = False

        # Handle input image for image-to-video
        input_image = None
        for msg in messages:
            if msg.get("role") == "user" and isinstance(msg.get("content"), list):
                for part in msg["content"]:
                    if part.get("type") == "image":
                        input_image = part.get("image_url", {}).get("url")
                        break

        if input_image:
            body["prompt_image"] = input_image

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/text-to-video",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: RunwayVideoOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        request = self.prepare_request(model, messages, config, options, auth_headers)
        request.url = f"{self.base_url}/text-to-video/stream"
        return request

    def parse_response(self, data: dict[str, Any]) -> list[Asset]:
        from app.modules.ai.adapters.media import asset_url, asset_base64

        assets = []
        # Runway returns task ID for polling, or direct result
        if "task_id" in data:
            # Async task - would need polling
            pass
        elif "output" in data:
            for item in data["output"]:
                if isinstance(item, str):
                    assets.append(asset_url(item))
                elif isinstance(item, dict) and "url" in item:
                    assets.append(asset_url(item["url"]))
        return assets

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        if not line.startswith("data: "):
            return None
        data_str = line[6:]
        if data_str == "[DONE]":
            return StreamChunk(is_final=True)
        try:
            data = json.loads(data_str)

            if "progress" in data:
                return StreamChunk(
                    content=f"Progress: {data['progress']}%",
                    provider_metadata={"progress": data["progress"]},
                )

            if "output" in data:
                return StreamChunk(
                    content="Video generated",
                    provider_metadata={"output": data["output"]},
                )

            if "error" in data:
                return StreamChunk(
                    error=data["error"].get("message", "Unknown error"),
                    is_final=True,
                )

        except json.JSONDecodeError:
            pass
        return None


# ---------------------------------------------------------------------------
# Fal Video Protocol
# ---------------------------------------------------------------------------

@dataclass
class FalVideoOptions(VideoGenerationOptions):
    """Fal Video-specific options."""

    # Fal-specific parameters
    num_frames: int = 16
    guidance_scale: float = 7.5
    num_inference_steps: int = 50


class FalVideoProtocol(Protocol[FalVideoOptions]):
    """Fal Video Generation Protocol."""

    DEFAULT_BASE_URL = "https://queue.fal.run"
    PROTOCOL_NAME = "fal-video"

    def __init__(self, model: str = "fal-ai/fast-svd") -> None:
        super().__init__()
        self.model_name = model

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
        options: FalVideoOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        prompt = options.prompt
        if not prompt and messages:
            for msg in reversed(messages):
                if msg["role"] == "user":
                    prompt = msg["content"]
                    break

        body: dict[str, Any] = {
            "prompt": prompt,
            "num_frames": options.num_frames,
            "guidance_scale": options.guidance_scale,
            "num_inference_steps": options.num_inference_steps,
            "fps": options.fps,
            "width": options.width,
            "height": options.height,
        }

        if options.seed is not None:
            body["seed"] = options.seed
        if options.negative_prompt:
            body["negative_prompt"] = options.negative_prompt

        # Handle input image/video
        input_media = None
        for msg in messages:
            if msg.get("role") == "user" and isinstance(msg.get("content"), list):
                for part in msg["content"]:
                    if part.get("type") in ("image", "video"):
                        input_media = part.get(f"{part['type']}_url", {}).get("url")
                        break

        if input_media:
            body["input_video" if part.get("type") == "video" else "input_image"] = input_media

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/{model or self.model_name}",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: FalVideoOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        # Fal uses queue-based async
        return self.prepare_request(model, messages, config, options, auth_headers)

    def parse_response(self, data: dict[str, Any]) -> list[Asset]:
        from app.modules.ai.adapters.media import asset_url

        assets = []
        if "video" in data:
            video = data["video"]
            if isinstance(video, dict) and "url" in video:
                assets.append(asset_url(video["url"]))
            elif isinstance(video, str):
                assets.append(asset_url(video))
        elif "output" in data:
            for item in data["output"]:
                if isinstance(item, dict) and "url" in item:
                    assets.append(asset_url(item["url"]))
        return assets

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        if not line.startswith("data: "):
            return None
        data_str = line[6:]
        if data_str == "[DONE]":
            return StreamChunk(is_final=True)
        try:
            data = json.loads(data_str)

            if "status" in data:
                return StreamChunk(
                    content=f"Status: {data['status']}",
                    provider_metadata={"status": data["status"]},
                )

            if "logs" in data:
                for log in data["logs"]:
                    return StreamChunk(content=log.get("message", ""))

        except json.JSONDecodeError:
            pass
        return None


# ---------------------------------------------------------------------------
# Google Veo Protocol
# ---------------------------------------------------------------------------

@dataclass
class VeoVideoOptions(VideoGenerationOptions):
    """Google Veo-specific options."""

    person_generation: str = "allow_adult"  # "allow_adult", "dont_allow"
    safety_filter_level: str = "block_some"  # "block_some", "block_few", "block_most"


class VeoVideoProtocol(Protocol[VeoVideoOptions]):
    """Google Veo Video Generation Protocol."""

    DEFAULT_BASE_URL = "https://aiplatform.googleapis.com/v1"
    PROTOCOL_NAME = "google-veo"

    def __init__(
        self,
        project_id: str,
        location: str = "us-central1",
        model: str = "veo-2.0",
    ) -> None:
        super().__init__(f"https://{location}-aiplatform.googleapis.com/v1/projects/{project_id}/locations/{location}/publishers/google/models/{model}")
        self.project_id = project_id
        self.location = location
        self.model_name = model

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
        options: VeoVideoOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        prompt = options.prompt
        if not prompt and messages:
            for msg in reversed(messages):
                if msg["role"] == "user":
                    prompt = msg["content"]
                    break

        body: dict[str, Any] = {
            "instances": [{
                "prompt": prompt,
            }],
            "parameters": {
                "duration": int(options.duration_seconds),
                "aspect_ratio": options.aspect_ratio,
                "person_generation": options.person_generation,
                "safety_filter_level": options.safety_filter_level,
            },
        }

        if options.seed is not None:
            body["parameters"]["seed"] = options.seed
        if options.negative_prompt:
            body["parameters"]["negative_prompt"] = options.negative_prompt

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}:predictLongRunning",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: VeoVideoOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        # Veo uses long-running operations
        return self.prepare_request(model, messages, config, options, auth_headers)

    def parse_response(self, data: dict[str, Any]) -> list[Asset]:
        from app.modules.ai.adapters.media import asset_url

        assets = []
        # Veo returns operation name for polling
        if "name" in data:
            # Operation started - would need polling
            pass
        elif "response" in data and "videos" in data["response"]:
            for video in data["response"]["videos"]:
                if "gcs_uri" in video:
                    assets.append(asset_url(video["gcs_uri"]))
        return assets

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        if not line.startswith("data: "):
            return None
        data_str = line[6:]
        try:
            data = json.loads(data_str)

            if "done" in data and data["done"]:
                return StreamChunk(is_final=True)

            if "metadata" in data:
                progress = data["metadata"].get("progress", 0)
                return StreamChunk(
                    content=f"Progress: {progress}%",
                    provider_metadata={"progress": progress},
                )

        except json.JSONDecodeError:
            pass
        return None


# ---------------------------------------------------------------------------
# XAI Video Protocol
# ---------------------------------------------------------------------------

@dataclass
class XAIVideoOptions(VideoGenerationOptions):
    """XAI Video-specific options."""

    pass


class XAIVideoProtocol(Protocol[XAIVideoOptions]):
    """XAI Video Generation Protocol."""

    DEFAULT_BASE_URL = "https://api.x.ai/v1"
    PROTOCOL_NAME = "xai-video"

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
        options: XAIVideoOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        prompt = options.prompt
        if not prompt and messages:
            for msg in reversed(messages):
                if msg["role"] == "user":
                    prompt = msg["content"]
                    break

        body: dict[str, Any] = {
            "model": model or "video-1",
            "prompt": prompt,
            "duration": int(options.duration_seconds),
            "resolution": f"{options.width}x{options.height}",
            "fps": options.fps,
        }

        if options.seed is not None:
            body["seed"] = options.seed
        if options.negative_prompt:
            body["negative_prompt"] = options.negative_prompt

        return PreparedRequest(
            method="POST",
            url=f"{self.base_url}/video/generations",
            headers=auth_headers,
            body=body,
        )

    def prepare_stream_request(
        self,
        model: str,
        messages: list[dict[str, str]],
        config: LLMConfig,
        options: XAIVideoOptions,
        auth_headers: dict[str, str],
    ) -> PreparedRequest:
        return self.prepare_request(model, messages, config, options, auth_headers)

    def parse_response(self, data: dict[str, Any]) -> list[Asset]:
        from app.modules.ai.adapters.media import asset_url

        assets = []
        if "data" in data:
            for item in data["data"]:
                if "url" in item:
                    assets.append(asset_url(item["url"]))
        return assets

    def parse_stream_chunk(self, line: str) -> Optional[StreamChunk]:
        if not line.startswith("data: "):
            return None
        data_str = line[6:]
        try:
            data = json.loads(data_str)

            if "progress" in data:
                return StreamChunk(
                    content=f"Progress: {data['progress']}%",
                    provider_metadata={"progress": data["progress"]},
                )

        except json.JSONDecodeError:
            pass
        return None


# ---------------------------------------------------------------------------
# Factory Functions
# ---------------------------------------------------------------------------

def create_runway_video_protocol(model: str = "gen3a_turbo") -> RunwayVideoProtocol:
    """Create Runway video protocol."""
    return RunwayVideoProtocol()


def create_fal_video_protocol(model: str = "fal-ai/fast-svd") -> FalVideoProtocol:
    """Create Fal video protocol."""
    return FalVideoProtocol(model)


def create_veo_video_protocol(project_id: str, location: str = "us-central1", model: str = "veo-2.0") -> VeoVideoProtocol:
    """Create Google Veo video protocol."""
    return VeoVideoProtocol(project_id, location, model)


def create_xai_video_protocol() -> XAIVideoProtocol:
    """Create XAI video protocol."""
    return XAIVideoProtocol()


# Video provider integration (for MediaClient)
def create_video_route(
    provider: str,
    model: str,
    executor: Any,
) -> Any:
    """Create a video generation route for a provider."""
    from app.modules.ai.adapters.generation import Route

    protocol_map = {
        "runway": create_runway_video_protocol(),
        "fal": create_fal_video_protocol(),
        "veo": None,  # Requires project_id
        "xai": create_xai_video_protocol(),
    }

    protocol = protocol_map.get(provider)
    if not protocol:
        raise ValueError(f"Unknown video provider: {provider}")

    # Return route compatible with MediaClient
    return Route(
        id=f"{provider}:{model}",
        kind="queued",
        start=None,  # Would be implemented with provider-specific logic
    )


__all__ = [
    "VideoGenerationOptions",
    "RunwayVideoOptions",
    "RunwayVideoProtocol",
    "FalVideoOptions",
    "FalVideoProtocol",
    "VeoVideoOptions",
    "VeoVideoProtocol",
    "XAIVideoOptions",
    "XAIVideoProtocol",
    "create_runway_video_protocol",
    "create_fal_video_protocol",
    "create_veo_video_protocol",
    "create_xai_video_protocol",
    "create_video_route",
]