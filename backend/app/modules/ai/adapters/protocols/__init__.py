"""Protocol implementations for AI provider HTTP APIs."""

from app.modules.ai.adapters.protocols.openai_chat import OpenAIChatProtocol
from app.modules.ai.adapters.protocols.anthropic_messages import AnthropicMessagesProtocol
from app.modules.ai.adapters.protocols.google_gemini import GoogleGeminiProtocol
from app.modules.ai.adapters.protocols.openai_compatible import OpenAICompatibleProtocol
from app.modules.ai.adapters.protocols.openai_responses import OpenAIResponsesProtocol, OpenAIResponsesOptions
from app.modules.ai.adapters.protocols.openai_compatible_responses import (
    OpenAICompatibleResponsesProtocol,
    OpenAICompatibleResponsesOptions,
    create_groq_responses_protocol,
    create_together_responses_protocol,
    create_fireworks_responses_protocol,
    create_deepseek_responses_protocol,
    create_openrouter_responses_protocol,
)
from app.modules.ai.adapters.protocols.bedrock_converse import BedrockConverseProtocol
from app.modules.ai.adapters.protocols.bedrock_event_stream import BedrockEventStreamProtocol
from app.modules.ai.adapters.protocols.cohere_chat import CohereChatProtocol, CohereChatOptions, create_cohere_protocol
from app.modules.ai.adapters.protocols.video_generation import (
    VideoGenerationOptions,
    RunwayVideoOptions,
    RunwayVideoProtocol,
    FalVideoOptions,
    FalVideoProtocol,
    VeoVideoOptions,
    VeoVideoProtocol,
    XAIVideoOptions,
    XAIVideoProtocol,
    create_runway_video_protocol,
    create_fal_video_protocol,
    create_veo_video_protocol,
    create_xai_video_protocol,
)
from app.modules.ai.adapters.protocols.image_generation import (
    ImageGenerationOptions,
    OpenAIImageProtocol,
    AzureImageProtocol,
    BedrockImageProtocol,
    VertexImageProtocol,
    ReplicateImageProtocol,
)
from app.modules.ai.adapters.protocols.speech import (
    SpeechOptions,
    OpenAISpeechProtocol,
    ElevenLabsSpeechProtocol,
    CartesiaSpeechProtocol,
    TranscriptionOptions,
    OpenAITranscriptionProtocol,
    DeepgramTranscriptionProtocol,
    GoogleTranscriptionProtocol,
)

__all__ = [
    "OpenAIChatProtocol",
    "AnthropicMessagesProtocol",
    "GoogleGeminiProtocol",
    "OpenAICompatibleProtocol",
    "OpenAIResponsesProtocol",
    "OpenAIResponsesOptions",
    "OpenAICompatibleResponsesProtocol",
    "OpenAICompatibleResponsesOptions",
    "BedrockConverseProtocol",
    "BedrockEventStreamProtocol",
    "CohereChatProtocol",
    "CohereChatOptions",
    "create_cohere_protocol",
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
    "ImageGenerationOptions",
    "OpenAIImageProtocol",
    "AzureImageProtocol",
    "BedrockImageProtocol",
    "VertexImageProtocol",
    "ReplicateImageProtocol",
    "SpeechOptions",
    "OpenAISpeechProtocol",
    "ElevenLabsSpeechProtocol",
    "CartesiaSpeechProtocol",
    "TranscriptionOptions",
    "OpenAITranscriptionProtocol",
    "DeepgramTranscriptionProtocol",
    "GoogleTranscriptionProtocol",
    "create_groq_responses_protocol",
    "create_together_responses_protocol",
    "create_fireworks_responses_protocol",
    "create_deepseek_responses_protocol",
    "create_openrouter_responses_protocol",
]