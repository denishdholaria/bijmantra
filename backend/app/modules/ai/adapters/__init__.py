"""Provider adapters and registry for REEVU AI.

This module provides:
- New OpenCode-style provider packages (lazy-loaded)
- Unified event streaming (LLMEvent)
- Type-safe tool system (Tool, ToolRuntime)
- Media/Asset system for scientific artifacts
- Evaluation framework (LLM-as-judge)
- MCP (Model Context Protocol) integration
- Backward-compatible adapter interfaces
"""

# Protocols (no circular deps)
from app.modules.ai.adapters.protocols import (
    OpenAIChatProtocol,
    AnthropicMessagesProtocol,
    GoogleGeminiProtocol,
    OpenAICompatibleProtocol,
    OpenAIResponsesProtocol,
    OpenAIResponsesOptions,
    OpenAICompatibleResponsesProtocol,
    OpenAICompatibleResponsesOptions,
    BedrockConverseProtocol,
    BedrockEventStreamProtocol,
    CohereChatProtocol,
    CohereChatOptions,
    create_cohere_protocol,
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
    create_groq_responses_protocol,
    create_together_responses_protocol,
    create_fireworks_responses_protocol,
    create_deepseek_responses_protocol,
    create_openrouter_responses_protocol,
)

# Provider registry (upgraded)
from app.modules.ai.adapters.provider_registry_v2 import ProviderRegistry

# Backward-compatible adapter layer
from app.modules.ai.adapters.new_adapter_layer import (
    NewProviderAdapter,
    create_adapter,
    create_all_adapters,
)

# Legacy adapters (kept for backward compatibility)
from app.modules.ai.adapters.anthropic_adapter import AnthropicAdapter
from app.modules.ai.adapters.base import IProviderAdapter
from app.modules.ai.adapters.google_adapter import GoogleAdapter
from app.modules.ai.adapters.groq_adapter import GroqAdapter
from app.modules.ai.adapters.huggingface_adapter import HuggingFaceAdapter
from app.modules.ai.adapters.nvidia_nim_adapter import NvidiaNimAdapter
from app.modules.ai.adapters.ollama_adapter import OllamaAdapter
from app.modules.ai.adapters.openai_adapter import OpenAIAdapter
from app.modules.ai.adapters.opencode_zen_adapter import OpencodeZenAdapter
from app.modules.ai.adapters.provider_registry import ProviderRegistry as LegacyProviderRegistry

# New: Unified Event Streaming
from app.modules.ai.adapters.events import (
    FinishReason,
    FinishReasonDetails,
    Usage,
    LLMEvent,
    TextStart,
    TextDelta,
    TextEnd,
    ReasoningStart,
    ReasoningDelta,
    ReasoningEnd,
    ToolInputStart,
    ToolInputDelta,
    ToolInputEnd,
    ToolCall,
    ToolResult,
    ToolError,
    StepStart,
    StepFinish,
    Finish,
    ProviderError,
    LLMEventFactory,
    LLMEventGuards,
    ResponseState,
    LLMResponse,
    empty_response_state,
    reduce_response_state,
    complete_response,
    fold_events,
)

# New: Type-Safe Tool System
from app.modules.ai.adapters.tools import (
    ToolSchema,
    ToolDefinition,
    Tool,
    ToolExecuteContext,
    ToolResultValue,
    ToolSuccess,
    ToolFailure,
    DispatchResult,
    ToolRuntime,
    create_example_tools,
)

# New: Media/Asset System
from app.modules.ai.adapters.media import (
    MediaKind,
    kind_of,
    Source,
    BytesSource,
    Base64Source,
    UrlSource,
    RefSource,
    AssetInfo,
    ProviderNotice,
    Asset,
    asset_bytes,
    asset_base64,
    asset_url,
    asset_ref,
    parse_data_url,
    asset_file,
    write_asset,
    GenerationOptions,
    MediaRequest,
    MediaResponse,
    MediaRoute,
    MediaClient,
    media_client,
)

# New: Evaluation Framework
from app.modules.ai.adapters.evaluation import (
    EvaluationInput,
    QuestionType,
    ChoiceCriteria,
    ScoreCriteria,
    BooleanCriteria,
    ChoiceQuestion,
    ScoreQuestion,
    BooleanQuestion,
    EvaluationQuestion,
    EvaluationQuestions,
    ChoiceAnswer,
    ScoreAnswer,
    BooleanAnswer,
    EvaluationAnswer,
    AnswersFor,
    answer_for,
    EvaluationRequest,
    EvaluationResponse,
    EvaluationRoute,
    EvaluationModel,
    EvaluationTemplates,
    EvaluationRunner,
    EvaluationAggregate,
    aggregate_evaluations,
    HeuristicEvaluator,
    evaluation_runner,
    heuristic_evaluator,
)

# New: MCP Integration
from app.modules.ai.adapters.mcp import (
    MCPTool,
    MCPToolCall,
    MCPToolResult,
    MCPInitializeParams,
    MCPInitializeResult,
    MCPServer,
    MCPClientOptions,
    MCPClientConnection,
    create_bijmantra_mcp_server,
    mcp_tools_to_tool_definitions,
    tool_definitions_to_mcp_tools,
)

# New: Providers
from app.modules.ai.adapters.providers import (
    BedrockProvider,
    BedrockProviderOptions,
    AzureProvider,
    AzureProviderOptions,
    VertexProvider,
    VertexProviderOptions,
    CohereProvider,
    CohereProviderOptions,
    RunwayProvider,
    RunwayProviderOptions,
    FalProvider,
    FalProviderOptions,
    VeoProvider,
    VeoProviderOptions,
    XAIProvider,
    XAIProviderOptions,
    MistralProvider,
    MistralProviderOptions,
    VeniceProvider,
    VeniceProviderOptions,
    StabilityProvider,
    StabilityProviderOptions,
    AssemblyAIProvider,
    AssemblyAITranscriptionOptions,
    ElevenLabsTranscriptionProvider,
    ElevenLabsTranscriptionOptions,
    DeepgramSpeechProvider,
    DeepgramSpeechOptions,
    ReplicateProvider,
    ReplicateProviderOptions,
    CerebrasProvider,
    CerebrasProviderOptions,
    DigitalOceanProvider,
    DigitalOceanProviderOptions,
    CloudflareWorkersAIProvider,
    CloudflareWorkersAIProviderOptions,
    VercelAIGatewayProvider,
    VercelAIGatewayProviderOptions,
)

# New: Error Classification & Retry
from app.modules.ai.adapters.errors import (
    AIErrorReason,
    AIError,
    RETRYABLE_REASONS,
    classify_provider_error,
    RetryPolicy,
    execute_with_retry,
    CompactionOptions,
    handle_context_overflow,
)

# New: Request Executor
from app.modules.ai.adapters.executor import (
    HttpMiddleware,
    MiddlewareChain,
    PreparedRequest,
    ExecutionResult,
    RequestExecutor,
    Transport,
    HttpTransport,
    logging_middleware,
    timing_middleware,
    auth_middleware,
    retry_middleware,
    create_executor,
)

# New: Transport
from app.modules.ai.adapters.transport import (
    WebSocketFrame,
    WebSocketMessage,
    WebSocketFraming,
    WebSocketChannelExecutor,
    WebSocketPreparedRequest,
    WebSocketTransport,
    WebSocketServer,
    create_websocket_executor,
    create_websocket_transport,
    create_websocket_server,
)

# New: Process Isolation
from app.modules.ai.adapters.process_isolation import (
    ProcessConfig,
    IPCMessageType,
    IPCMessage,
    PersistentProtocol,
    AgentProcessState,
    AgentProcess,
    AgentProcessManager,
    AgentProcessWrapper,
    create_agent_process_manager,
    spawn_agent,
)

# New: Conversation Persistence
from app.modules.ai.adapters.conversation import (
    BranchType,
    MessageVersion,
    ConversationMessage,
    ConversationBranch,
    Conversation,
    ConversationStore,
    conversation_store,
)

# New: Versioned API
from app.modules.ai.adapters.versioned_api import (
    APIVersion,
    ProviderContract,
    VersionedProvider,
    APIVersionManager,
    version_manager,
    get_version_manager,
    register_provider_versions,
    create_openai_contract,
    create_anthropic_contract,
)

# New: Cache Policy
from app.modules.ai.adapters.cache_policy import (
    CacheControl,
    CachePolicyConfig,
    DEFAULT_CACHE_POLICY,
    apply_cache_policy,
    get_cache_usage,
)

# New: Compaction
from app.modules.ai.adapters.compaction import (
    CompactionOptions,
    CompactionResult,
    CompactionStrategy,
    SummarizationCompaction,
    TruncationCompaction,
    SlidingWindowCompaction,
    CompactionManager,
    EndpointCompaction,
    create_summarization_compactor,
    create_compaction_manager,
)

# New: Generation/Await
from app.modules.ai.adapters.generation import (
    GenerationStatus,
    GenerationOptions,
    Poll,
    Snapshot,
    Generation,
    GenerationClient,
    InMemoryGenerationStore,
    create_in_memory_generation_client,
    Route,
    make_media_route,
)

# New: Effort Updates
from app.modules.ai.adapters.effort_updates import (
    EffortConfig,
    apply_effort_updates,
    effort_to_tokens,
    tokens_to_effort,
)

# New: Partial JSON
from app.modules.ai.adapters.partial_json import (
    PartialJSONOptions,
    PartialJSONParser,
    parse_partial_json,
    try_parse_complete,
    StreamingToolInputParser,
)

# New: Image Generation Protocols
from app.modules.ai.adapters.protocols.image_generation import (
    ImageGenerationOptions,
    OpenAIImageProtocol,
    AzureImageProtocol,
    BedrockImageProtocol,
    VertexImageProtocol,
    ReplicateImageProtocol,
    create_openai_image_protocol,
    create_azure_image_protocol,
    create_bedrock_image_protocol,
    create_vertex_image_protocol,
    create_replicate_image_protocol,
)

# New: Speech/Transcription Protocols
from app.modules.ai.adapters.protocols.speech import (
    SpeechOptions,
    OpenAISpeechProtocol,
    ElevenLabsSpeechProtocol,
    CartesiaSpeechProtocol,
    TranscriptionOptions,
    OpenAITranscriptionProtocol,
    DeepgramTranscriptionProtocol,
    GoogleTranscriptionProtocol,
    create_openai_speech_protocol,
    create_elevenlabs_speech_protocol,
    create_cartesia_speech_protocol,
    create_openai_transcription_protocol,
    create_deepgram_transcription_protocol,
    create_google_transcription_protocol,
)

# Lazy provider package access
def _get_providers():
    from app.modules.ai.adapters.providers import providers as _providers
    return _providers

def _get_provider_registry():
    from app.modules.ai.adapters.provider_registry_v2 import ProviderRegistry as _ProviderRegistry
    return _ProviderRegistry

class _AdapterProxy:
    """Proxy to lazily access provider packages."""

    @property
    def openai(self):
        return _get_providers().openai_provider

    @property
    def anthropic(self):
        return _get_providers().anthropic_provider

    @property
    def google(self):
        return _get_providers().google_provider

    @property
    def groq(self):
        return _get_providers().groq

    @property
    def together(self):
        return _get_providers().together

    @property
    def openrouter(self):
        return _get_providers().openrouter

    @property
    def fireworks(self):
        return _get_providers().fireworks

    @property
    def deepseek(self):
        return _get_providers().deepseek

    @property
    def nvidia_nim(self):
        return _get_providers().nvidia_nim

    @property
    def opencode_zen(self):
        return _get_providers().opencode_zen

    @property
    def bedrock(self):
        return _get_providers().bedrock_provider

    @property
    def azure(self):
        return _get_providers().azure_provider

    @property
    def vertex(self):
        return _get_providers().vertex_provider

    @property
    def cohere(self):
        return _get_providers().cohere_provider

    @property
    def mistral(self):
        return _get_providers().mistral_provider

    @property
    def venice(self):
        return _get_providers().venice_provider

    @property
    def stability(self):
        return _get_providers().stability_provider

    @property
    def assemblyai_transcription(self):
        return _get_providers().assemblyai_transcription_provider

    @property
    def elevenlabs_transcription(self):
        return _get_providers().elevenlabs_transcription_provider

    @property
    def deepgram_speech(self):
        return _get_providers().deepgram_speech_provider

    @property
    def replicate(self):
        return _get_providers().replicate_provider

    @property
    def cerebras(self):
        return _get_providers().cerebras_provider

    @property
    def digitalocean(self):
        return _get_providers().digitalocean_provider

    @property
    def cloudflare_workers_ai(self):
        return _get_providers().cloudflare_workers_ai_provider

    @property
    def vercel_ai_gateway(self):
        return _get_providers().vercel_ai_gateway_provider

    # Configuration functions
    @property
    def openai_configure(self):
        return _get_providers().openai_configure

    @property
    def anthropic_configure(self):
        return _get_providers().anthropic_configure

    @property
    def google_configure(self):
        return _get_providers().google_configure

    @property
    def openai_compatible_configure(self):
        return _get_providers().openai_compatible_configure

    @property
    def bedrock_configure(self):
        return _get_providers().bedrock_configure

    @property
    def azure_configure(self):
        return _get_providers().azure_configure

    @property
    def vertex_configure(self):
        return _get_providers().vertex_configure

    @property
    def cohere_configure(self):
        return _get_providers().cohere_configure

    @property
    def runway_configure(self):
        return _get_providers().runway_configure

    @property
    def fal_configure(self):
        return _get_providers().fal_configure

    @property
    def veo_configure(self):
        return _get_providers().veo_configure

    @property
    def xai_configure(self):
        return _get_providers().xai_configure

    # Model creation functions
    @property
    def openai_model(self):
        return _get_providers().openai_model

    @property
    def anthropic_model(self):
        return _get_providers().anthropic_model

    @property
    def google_model(self):
        return _get_providers().google_model

    @property
    def openai_compatible_model(self):
        return _get_providers().openai_compatible_model

    # Factory functions
    @property
    def create_groq_provider(self):
        return _get_providers().create_groq_provider

    @property
    def create_together_provider(self):
        return _get_providers().create_together_provider

    @property
    def create_openrouter_provider(self):
        return _get_providers().create_openrouter_provider

    @property
    def create_fireworks_provider(self):
        return _get_providers().create_fireworks_provider

    @property
    def create_deepseek_provider(self):
        return _get_providers().create_deepseek_provider

    @property
    def create_nvidia_nim_provider(self):
        return _get_providers().create_nvidia_nim_provider

    @property
    def create_opencode_zen_provider(self):
        return _get_providers().create_opencode_zen_provider


class _RegistryProxy:
    """Proxy to lazily access ProviderRegistry."""

    def __call__(self):
        return _get_provider_registry()()

    def __getattr__(self, name):
        return getattr(_get_provider_registry(), name)


providers = _AdapterProxy()
ProviderRegistry = _RegistryProxy()

__all__ = [
    # Lazy provider access
    "providers",
    "ProviderRegistry",
    # Protocols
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
    "create_groq_responses_protocol",
    "create_together_responses_protocol",
    "create_fireworks_responses_protocol",
    "create_deepseek_responses_protocol",
    "create_openrouter_responses_protocol",
    # Unified Event Streaming
    "FinishReason",
    "FinishReasonDetails",
    "Usage",
    "LLMEvent",
    "TextStart",
    "TextDelta",
    "TextEnd",
    "ReasoningStart",
    "ReasoningDelta",
    "ReasoningEnd",
    "ToolInputStart",
    "ToolInputDelta",
    "ToolInputEnd",
    "ToolCall",
    "ToolResult",
    "ToolError",
    "StepStart",
    "StepFinish",
    "Finish",
    "ProviderError",
    "LLMEventFactory",
    "LLMEventGuards",
    "ResponseState",
    "LLMResponse",
    "empty_response_state",
    "reduce_response_state",
    "complete_response",
    "fold_events",
    # Type-Safe Tool System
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
    # Media/Asset System
    "MediaKind",
    "kind_of",
    "Source",
    "BytesSource",
    "Base64Source",
    "UrlSource",
    "RefSource",
    "AssetInfo",
    "ProviderNotice",
    "Asset",
    "asset_bytes",
    "asset_base64",
    "asset_url",
    "asset_ref",
    "parse_data_url",
    "asset_file",
    "write_asset",
    "GenerationOptions",
    "MediaRequest",
    "MediaResponse",
    "MediaRoute",
    "MediaClient",
    "media_client",
    # Evaluation Framework
    "EvaluationInput",
    "QuestionType",
    "ChoiceCriteria",
    "ScoreCriteria",
    "BooleanCriteria",
    "ChoiceQuestion",
    "ScoreQuestion",
    "BooleanQuestion",
    "EvaluationQuestion",
    "EvaluationQuestions",
    "ChoiceAnswer",
    "ScoreAnswer",
    "BooleanAnswer",
    "EvaluationAnswer",
    "AnswersFor",
    "answer_for",
    "EvaluationRequest",
    "EvaluationResponse",
    "EvaluationRoute",
    "EvaluationModel",
    "EvaluationTemplates",
    "EvaluationRunner",
    "EvaluationAggregate",
    "aggregate_evaluations",
    "HeuristicEvaluator",
    "evaluation_runner",
    "heuristic_evaluator",
    # MCP Integration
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
    # Providers
    "BedrockProvider",
    "BedrockProviderOptions",
    "AzureProvider",
    "AzureProviderOptions",
    "VertexProvider",
    "VertexProviderOptions",
    "CohereProvider",
    "CohereProviderOptions",
    "RunwayProvider",
    "RunwayProviderOptions",
    "FalProvider",
    "FalProviderOptions",
    "VeoProvider",
    "VeoProviderOptions",
    "XAIProvider",
    "XAIProviderOptions",
    # Error Classification & Retry
    "AIErrorReason",
    "AIError",
    "RETRYABLE_REASONS",
    "classify_provider_error",
    "RetryPolicy",
    "execute_with_retry",
    "CompactionOptions",
    "handle_context_overflow",
    # Request Executor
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
    # Transport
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
    # Process Isolation
    "ProcessConfig",
    "IPCMessageType",
    "IPCMessage",
    "PersistentProtocol",
    "AgentProcessState",
    "AgentProcess",
    "AgentProcessManager",
    "AgentProcessWrapper",
    "create_agent_process_manager",
    "spawn_agent",
    # Conversation Persistence
    "BranchType",
    "MessageVersion",
    "ConversationMessage",
    "ConversationBranch",
    "Conversation",
    "ConversationStore",
    "conversation_store",
    # Versioned API
    "APIVersion",
    "ProviderContract",
    "VersionedProvider",
    "APIVersionManager",
    "version_manager",
    "get_version_manager",
    "register_provider_versions",
    "create_openai_contract",
    "create_anthropic_contract",
    # Cache Policy
    "CacheControl",
    "CachePolicyConfig",
    "DEFAULT_CACHE_POLICY",
    "apply_cache_policy",
    "get_cache_usage",
    # Compaction
    "CompactionOptions",
    "CompactionResult",
    "CompactionStrategy",
    "SummarizationCompaction",
    "TruncationCompaction",
    "SlidingWindowCompaction",
    "CompactionManager",
    "EndpointCompaction",
    "create_summarization_compactor",
    "create_compaction_manager",
    # Generation/Await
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
    # Effort Updates
    "EffortConfig",
    "apply_effort_updates",
    "effort_to_tokens",
    "tokens_to_effort",
    # Partial JSON
    "PartialJSONOptions",
    "PartialJSONParser",
    "parse_partial_json",
    "try_parse_complete",
    "StreamingToolInputParser",
    # Image Generation Protocols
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
    # Speech/Transcription Protocols
    "SpeechOptions",
    "OpenAISpeechProtocol",
    "ElevenLabsSpeechProtocol",
    "CartesiaSpeechProtocol",
    "TranscriptionOptions",
    "OpenAITranscriptionProtocol",
    "DeepgramTranscriptionProtocol",
    "GoogleTranscriptionProtocol",
    "create_openai_speech_protocol",
    "create_elevenlabs_speech_protocol",
    "create_cartesia_speech_protocol",
    "create_openai_transcription_protocol",
    "create_deepgram_transcription_protocol",
    "create_google_transcription_protocol",
    # Backward-compatible layer
    "NewProviderAdapter",
    "create_adapter",
    "create_all_adapters",
    # Legacy (deprecated - will be removed)
    "AnthropicAdapter",
    "GoogleAdapter",
    "GroqAdapter",
    "HuggingFaceAdapter",
    "NvidiaNimAdapter",
    "OllamaAdapter",
    "OpenAIAdapter",
    "OpencodeZenAdapter",
    "IProviderAdapter",
    "LegacyProviderRegistry",
]