"""Provider packages for AI model calling.

Each provider follows the OpenCode pattern:
- configure(): Factory to create a configured provider
- model(): Create a model directly
- provider: Default configured instance (from settings)
- Provider-specific options classes

Usage:
    from app.modules.ai.adapters.providers import openai, anthropic, google

    # Direct model creation
    model = openai.model("gpt-4o", api_key="sk-...")
    result = await model.generate([{"role": "user", "content": "Hello"}])

    # Or use configured provider
    provider = openai.configure(api_key="sk-...")
    model = provider.model("gpt-4o")
"""

# Lazy imports to avoid circular dependencies
_openai_module = None
_anthropic_module = None
_google_module = None
_openai_compatible_module = None
_bedrock_module = None
_azure_module = None
_vertex_module = None
_cohere_module = None
_runway_module = None
_fal_module = None
_veo_module = None
_xai_module = None
_mistral_module = None
_venice_module = None
_stability_module = None
_assemblyai_module = None
_elevenlabs_transcription_module = None
_deepgram_speech_module = None
_replicate_module = None
_cerebras_module = None
_digitalocean_module = None
_cloudflare_workers_ai_module = None
_vercel_ai_gateway_module = None


def _get_openai():
    global _openai_module
    if _openai_module is None:
        from app.modules.ai.adapters.providers import openai as _openai_module
    return _openai_module


def _get_anthropic():
    global _anthropic_module
    if _anthropic_module is None:
        from app.modules.ai.adapters.providers import anthropic as _anthropic_module
    return _anthropic_module


def _get_google():
    global _google_module
    if _google_module is None:
        from app.modules.ai.adapters.providers import google as _google_module
    return _google_module


def _get_openai_compatible():
    global _openai_compatible_module
    if _openai_compatible_module is None:
        from app.modules.ai.adapters.providers import openai_compatible as _openai_compatible_module
    return _openai_compatible_module


def _get_bedrock():
    global _bedrock_module
    if _bedrock_module is None:
        from app.modules.ai.adapters.providers import bedrock as _bedrock_module
    return _bedrock_module


def _get_azure():
    global _azure_module
    if _azure_module is None:
        from app.modules.ai.adapters.providers import azure as _azure_module
    return _azure_module


def _get_vertex():
    global _vertex_module
    if _vertex_module is None:
        from app.modules.ai.adapters.providers import vertex as _vertex_module
    return _vertex_module


def _get_cohere():
    global _cohere_module
    if _cohere_module is None:
        from app.modules.ai.adapters.providers import cohere as _cohere_module
    return _cohere_module


def _get_runway():
    global _runway_module
    if _runway_module is None:
        from app.modules.ai.adapters.providers import runway as _runway_module
    return _runway_module


def _get_fal():
    global _fal_module
    if _fal_module is None:
        from app.modules.ai.adapters.providers import fal as _fal_module
    return _fal_module


def _get_veo():
    global _veo_module
    if _veo_module is None:
        from app.modules.ai.adapters.providers import veo as _veo_module
    return _veo_module


def _get_xai():
    global _xai_module
    if _xai_module is None:
        from app.modules.ai.adapters.providers import xai as _xai_module
    return _xai_module


def _get_mistral():
    global _mistral_module
    if _mistral_module is None:
        from app.modules.ai.adapters.providers import mistral as _mistral_module
    return _mistral_module


def _get_venice():
    global _venice_module
    if _venice_module is None:
        from app.modules.ai.adapters.providers import venice as _venice_module
    return _venice_module


def _get_stability():
    global _stability_module
    if _stability_module is None:
        from app.modules.ai.adapters.providers import stability as _stability_module
    return _stability_module


def _get_assemblyai():
    global _assemblyai_module
    if _assemblyai_module is None:
        from app.modules.ai.adapters.providers import assemblyai as _assemblyai_module
    return _assemblyai_module


def _get_elevenlabs_transcription():
    global _elevenlabs_transcription_module
    if _elevenlabs_transcription_module is None:
        from app.modules.ai.adapters.providers import elevenlabs_transcription as _elevenlabs_transcription_module
    return _elevenlabs_transcription_module


def _get_deepgram_speech():
    global _deepgram_speech_module
    if _deepgram_speech_module is None:
        from app.modules.ai.adapters.providers import deepgram_speech as _deepgram_speech_module
    return _deepgram_speech_module


def _get_replicate():
    global _replicate_module
    if _replicate_module is None:
        from app.modules.ai.adapters.providers import replicate as _replicate_module
    return _replicate_module


def _get_cerebras():
    global _cerebras_module
    if _cerebras_module is None:
        from app.modules.ai.adapters.providers import cerebras as _cerebras_module
    return _cerebras_module


def _get_digitalocean():
    global _digitalocean_module
    if _digitalocean_module is None:
        from app.modules.ai.adapters.providers import digitalocean as _digitalocean_module
    return _digitalocean_module


def _get_cloudflare_workers_ai():
    global _cloudflare_workers_ai_module
    if _cloudflare_workers_ai_module is None:
        from app.modules.ai.adapters.providers import cloudflare_workers_ai as _cloudflare_workers_ai_module
    return _cloudflare_workers_ai_module


def _get_vercel_ai_gateway():
    global _vercel_ai_gateway_module
    if _vercel_ai_gateway_module is None:
        from app.modules.ai.adapters.providers import vercel_ai_gateway as _vercel_ai_gateway_module
    return _vercel_ai_gateway_module


# Re-export main classes and functions via properties
class _ProvidersProxy:
    """Proxy to lazily load provider modules."""

    @property
    def OpenAIProvider(self):
        return _get_openai().OpenAIProvider

    @property
    def OpenAIProviderOptions(self):
        return _get_openai().OpenAIProviderOptions

    @property
    def openai_configure(self):
        return _get_openai().configure

    @property
    def openai_model(self):
        return _get_openai().model

    @property
    def openai_provider(self):
        return _get_openai().provider

    @property
    def AnthropicProvider(self):
        return _get_anthropic().AnthropicProvider

    @property
    def AnthropicProviderOptions(self):
        return _get_anthropic().AnthropicProviderOptions

    @property
    def anthropic_configure(self):
        return _get_anthropic().configure

    @property
    def anthropic_model(self):
        return _get_anthropic().model

    @property
    def anthropic_provider(self):
        return _get_anthropic().provider

    @property
    def GoogleProvider(self):
        return _get_google().GoogleProvider

    @property
    def GoogleProviderOptions(self):
        return _get_google().GoogleProviderOptions

    @property
    def google_configure(self):
        return _get_google().configure

    @property
    def google_model(self):
        return _get_google().model

    @property
    def google_provider(self):
        return _get_google().provider

    @property
    def BedrockProvider(self):
        return _get_bedrock().BedrockProvider

    @property
    def BedrockProviderOptions(self):
        return _get_bedrock().BedrockProviderOptions

    @property
    def bedrock_configure(self):
        return _get_bedrock().configure

    @property
    def bedrock_model(self):
        return _get_bedrock().model

    @property
    def bedrock_provider(self):
        return _get_bedrock().provider

    @property
    def AzureProvider(self):
        return _get_azure().AzureProvider

    @property
    def AzureProviderOptions(self):
        return _get_azure().AzureProviderOptions

    @property
    def azure_configure(self):
        return _get_azure().configure

    @property
    def azure_model(self):
        return _get_azure().model

    @property
    def azure_provider(self):
        return _get_azure().provider

    @property
    def VertexProvider(self):
        return _get_vertex().VertexProvider

    @property
    def VertexProviderOptions(self):
        return _get_vertex().VertexProviderOptions

    @property
    def vertex_configure(self):
        return _get_vertex().configure

    @property
    def vertex_model(self):
        return _get_vertex().model

    @property
    def vertex_provider(self):
        return _get_vertex().provider

    @property
    def CohereProvider(self):
        return _get_cohere().CohereProvider

    @property
    def CohereProviderOptions(self):
        return _get_cohere().CohereProviderOptions

    @property
    def cohere_configure(self):
        return _get_cohere().configure

    @property
    def cohere_model(self):
        return _get_cohere().model

    @property
    def cohere_provider(self):
        return _get_cohere().provider

    @property
    def RunwayProvider(self):
        return _get_runway().RunwayProvider

    @property
    def RunwayProviderOptions(self):
        return _get_runway().RunwayProviderOptions

    @property
    def runway_configure(self):
        return _get_runway().configure

    @property
    def runway_model(self):
        return _get_runway().model

    @property
    def runway_provider(self):
        return _get_runway().provider

    @property
    def FalProvider(self):
        return _get_fal().FalProvider

    @property
    def FalProviderOptions(self):
        return _get_fal().FalProviderOptions

    @property
    def fal_configure(self):
        return _get_fal().configure

    @property
    def fal_model(self):
        return _get_fal().model

    @property
    def fal_provider(self):
        return _get_fal().provider

    @property
    def VeoProvider(self):
        return _get_veo().VeoProvider

    @property
    def VeoProviderOptions(self):
        return _get_veo().VeoProviderOptions

    @property
    def veo_configure(self):
        return _get_veo().configure

    @property
    def veo_model(self):
        return _get_veo().model

    @property
    def veo_provider(self):
        return _get_veo().provider

    @property
    def XAIProvider(self):
        return _get_xai().XAIProvider

    @property
    def XAIProviderOptions(self):
        return _get_xai().XAIProviderOptions

    @property
    def xai_configure(self):
        return _get_xai().configure

    @property
    def xai_model(self):
        return _get_xai().model

    @property
    def xai_provider(self):
        return _get_xai().provider

    @property
    def MistralProvider(self):
        return _get_mistral().MistralProvider

    @property
    def MistralProviderOptions(self):
        return _get_mistral().MistralProviderOptions

    @property
    def mistral_configure(self):
        return _get_mistral().configure

    @property
    def mistral_model(self):
        return _get_mistral().model

    @property
    def mistral_provider(self):
        return _get_mistral().provider

    @property
    def VeniceProvider(self):
        return _get_venice().VeniceProvider

    @property
    def VeniceProviderOptions(self):
        return _get_venice().VeniceProviderOptions

    @property
    def venice_configure(self):
        return _get_venice().configure

    @property
    def venice_model(self):
        return _get_venice().model

    @property
    def venice_provider(self):
        return _get_venice().provider

    @property
    def StabilityProvider(self):
        return _get_stability().StabilityProvider

    @property
    def StabilityProviderOptions(self):
        return _get_stability().StabilityProviderOptions

    @property
    def stability_configure(self):
        return _get_stability().configure

    @property
    def stability_model(self):
        return _get_stability().model

    @property
    def stability_provider(self):
        return _get_stability().provider

    @property
    def AssemblyAIProvider(self):
        return _get_assemblyai().AssemblyAIProvider

    @property
    def AssemblyAITranscriptionOptions(self):
        return _get_assemblyai().AssemblyAITranscriptionOptions

    @property
    def assemblyai_transcription_configure(self):
        return _get_assemblyai().configure

    @property
    def assemblyai_transcription_model(self):
        return _get_assemblyai().model

    @property
    def assemblyai_transcription_provider(self):
        return _get_assemblyai().provider

    @property
    def ElevenLabsTranscriptionProvider(self):
        return _get_elevenlabs_transcription().ElevenLabsTranscriptionProvider

    @property
    def ElevenLabsTranscriptionOptions(self):
        return _get_elevenlabs_transcription().ElevenLabsTranscriptionOptions

    @property
    def elevenlabs_transcription_configure(self):
        return _get_elevenlabs_transcription().configure

    @property
    def elevenlabs_transcription_model(self):
        return _get_elevenlabs_transcription().model

    @property
    def elevenlabs_transcription_provider(self):
        return _get_elevenlabs_transcription().provider

    @property
    def DeepgramSpeechProvider(self):
        return _get_deepgram_speech().DeepgramSpeechProvider

    @property
    def DeepgramSpeechOptions(self):
        return _get_deepgram_speech().DeepgramSpeechOptions

    @property
    def deepgram_speech_configure(self):
        return _get_deepgram_speech().configure

    @property
    def deepgram_speech_model(self):
        return _get_deepgram_speech().model

    @property
    def deepgram_speech_provider(self):
        return _get_deepgram_speech().provider

    @property
    def ReplicateProvider(self):
        return _get_replicate().ReplicateProvider

    @property
    def ReplicateProviderOptions(self):
        return _get_replicate().ReplicateProviderOptions

    @property
    def replicate_configure(self):
        return _get_replicate().configure

    @property
    def replicate_model(self):
        return _get_replicate().model

    @property
    def replicate_provider(self):
        return _get_replicate().provider

    @property
    def CerebrasProvider(self):
        return _get_cerebras().CerebrasProvider

    @property
    def CerebrasProviderOptions(self):
        return _get_cerebras().CerebrasProviderOptions

    @property
    def cerebras_configure(self):
        return _get_cerebras().configure

    @property
    def cerebras_model(self):
        return _get_cerebras().model

    @property
    def cerebras_provider(self):
        return _get_cerebras().provider

    @property
    def DigitalOceanProvider(self):
        return _get_digitalocean().DigitalOceanProvider

    @property
    def DigitalOceanProviderOptions(self):
        return _get_digitalocean().DigitalOceanProviderOptions

    @property
    def digitalocean_configure(self):
        return _get_digitalocean().configure

    @property
    def digitalocean_model(self):
        return _get_digitalocean().model

    @property
    def digitalocean_provider(self):
        return _get_digitalocean().provider

    @property
    def CloudflareWorkersAIProvider(self):
        return _get_cloudflare_workers_ai().CloudflareWorkersAIProvider

    @property
    def CloudflareWorkersAIProviderOptions(self):
        return _get_cloudflare_workers_ai().CloudflareWorkersAIProviderOptions

    @property
    def cloudflare_workers_ai_configure(self):
        return _get_cloudflare_workers_ai().configure

    @property
    def cloudflare_workers_ai_model(self):
        return _get_cloudflare_workers_ai().model

    @property
    def cloudflare_workers_ai_provider(self):
        return _get_cloudflare_workers_ai().provider

    @property
    def VercelAIGatewayProvider(self):
        return _get_vercel_ai_gateway().VercelAIGatewayProvider

    @property
    def VercelAIGatewayProviderOptions(self):
        return _get_vercel_ai_gateway().VercelAIGatewayProviderOptions

    @property
    def vercel_ai_gateway_configure(self):
        return _get_vercel_ai_gateway().configure

    @property
    def vercel_ai_gateway_model(self):
        return _get_vercel_ai_gateway().model

    @property
    def vercel_ai_gateway_provider(self):
        return _get_vercel_ai_gateway().provider

    @property
    def OpenAICompatibleProvider(self):
        return _get_openai_compatible().OpenAICompatibleProvider

    @property
    def OpenAICompatibleProviderOptions(self):
        return _get_openai_compatible().OpenAICompatibleProviderOptions

    @property
    def openai_compatible_configure(self):
        return _get_openai_compatible().configure

    @property
    def openai_compatible_model(self):
        return _get_openai_compatible().model

    @property
    def create_groq_provider(self):
        return _get_openai_compatible().create_groq_provider

    @property
    def create_together_provider(self):
        return _get_openai_compatible().create_together_provider

    @property
    def create_openrouter_provider(self):
        return _get_openai_compatible().create_openrouter_provider

    @property
    def create_fireworks_provider(self):
        return _get_openai_compatible().create_fireworks_provider

    @property
    def create_deepseek_provider(self):
        return _get_openai_compatible().create_deepseek_provider

    @property
    def create_nvidia_nim_provider(self):
        return _get_openai_compatible().create_nvidia_nim_provider

    @property
    def create_opencode_zen_provider(self):
        return _get_openai_compatible().create_opencode_zen_provider

    @property
    def groq(self):
        return _get_openai_compatible().groq

    @property
    def together(self):
        return _get_openai_compatible().together

    @property
    def openrouter(self):
        return _get_openai_compatible().openrouter

    @property
    def fireworks(self):
        return _get_openai_compatible().fireworks

    @property
    def deepseek(self):
        return _get_openai_compatible().deepseek

    @property
    def nvidia_nim(self):
        return _get_openai_compatible().nvidia_nim

    @property
    def opencode_zen(self):
        return _get_openai_compatible().opencode_zen


providers = _ProvidersProxy()

# Also provide direct access for common use cases
__all__ = [
    "providers",
    # Re-export provider classes for direct import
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
    "MistralProvider",
    "MistralProviderOptions",
    "VeniceProvider",
    "VeniceProviderOptions",
    "StabilityProvider",
    "StabilityProviderOptions",
    "AssemblyAIProvider",
    "AssemblyAITranscriptionOptions",
    "ElevenLabsTranscriptionProvider",
    "ElevenLabsTranscriptionOptions",
    "DeepgramSpeechProvider",
    "DeepgramSpeechOptions",
    "ReplicateProvider",
    "ReplicateProviderOptions",
    "CerebrasProvider",
    "CerebrasProviderOptions",
    "DigitalOceanProvider",
    "DigitalOceanProviderOptions",
    "CloudflareWorkersAIProvider",
    "CloudflareWorkersAIProviderOptions",
    "VercelAIGatewayProvider",
    "VercelAIGatewayProviderOptions",
]

# Import and re-export provider classes
from app.modules.ai.adapters.providers.bedrock import (
    BedrockProvider,
    BedrockProviderOptions,
    configure as bedrock_configure,
    model as bedrock_model,
    provider as bedrock_provider,
)
from app.modules.ai.adapters.providers.azure import (
    AzureProvider,
    AzureProviderOptions,
    configure as azure_configure,
    model as azure_model,
    provider as azure_provider,
)
from app.modules.ai.adapters.providers.vertex import (
    VertexProvider,
    VertexProviderOptions,
    configure as vertex_configure,
    model as vertex_model,
    provider as vertex_provider,
)
from app.modules.ai.adapters.providers.cohere import (
    CohereProvider,
    CohereProviderOptions,
    configure as cohere_configure,
    model as cohere_model,
    provider as cohere_provider,
)
from app.modules.ai.adapters.providers.runway import (
    RunwayProvider,
    RunwayProviderOptions,
    configure as runway_configure,
    model as runway_model,
    provider as runway_provider,
)
from app.modules.ai.adapters.providers.fal import (
    FalProvider,
    FalProviderOptions,
    configure as fal_configure,
    model as fal_model,
    provider as fal_provider,
)
from app.modules.ai.adapters.providers.veo import (
    VeoProvider,
    VeoProviderOptions,
    configure as veo_configure,
    model as veo_model,
    provider as veo_provider,
)
from app.modules.ai.adapters.providers.xai import (
    XAIProvider,
    XAIProviderOptions,
    configure as xai_configure,
    model as xai_model,
    provider as xai_provider,
)
from app.modules.ai.adapters.providers.mistral import (
    MistralProvider,
    MistralProviderOptions,
    configure as mistral_configure,
    model as mistral_model,
    provider as mistral_provider,
)
from app.modules.ai.adapters.providers.venice import (
    VeniceProvider,
    VeniceProviderOptions,
    configure as venice_configure,
    model as venice_model,
    provider as venice_provider,
)
from app.modules.ai.adapters.providers.stability import (
    StabilityProvider,
    StabilityProviderOptions,
    configure as stability_configure,
    model as stability_model,
    provider as stability_provider,
)
from app.modules.ai.adapters.providers.assemblyai import (
    AssemblyAIProvider,
    AssemblyAITranscriptionOptions,
    configure as assemblyai_transcription_configure,
    model as assemblyai_transcription_model,
    provider as assemblyai_transcription_provider,
)
from app.modules.ai.adapters.providers.elevenlabs_transcription import (
    ElevenLabsTranscriptionProvider,
    ElevenLabsTranscriptionOptions,
    configure as elevenlabs_transcription_configure,
    model as elevenlabs_transcription_model,
    provider as elevenlabs_transcription_provider,
)
from app.modules.ai.adapters.providers.deepgram_speech import (
    DeepgramSpeechProvider,
    DeepgramSpeechOptions,
    configure as deepgram_speech_configure,
    model as deepgram_speech_model,
    provider as deepgram_speech_provider,
)
from app.modules.ai.adapters.providers.replicate import (
    ReplicateProvider,
    ReplicateProviderOptions,
    configure as replicate_configure,
    model as replicate_model,
    provider as replicate_provider,
)
from app.modules.ai.adapters.providers.cerebras import (
    CerebrasProvider,
    CerebrasProviderOptions,
    configure as cerebras_configure,
    model as cerebras_model,
    provider as cerebras_provider,
)
from app.modules.ai.adapters.providers.digitalocean import (
    DigitalOceanProvider,
    DigitalOceanProviderOptions,
    configure as digitalocean_configure,
    model as digitalocean_model,
    provider as digitalocean_provider,
)
from app.modules.ai.adapters.providers.cloudflare_workers_ai import (
    CloudflareWorkersAIProvider,
    CloudflareWorkersAIProviderOptions,
    configure as cloudflare_workers_ai_configure,
    model as cloudflare_workers_ai_model,
    provider as cloudflare_workers_ai_provider,
)
from app.modules.ai.adapters.providers.vercel_ai_gateway import (
    VercelAIGatewayProvider,
    VercelAIGatewayProviderOptions,
    configure as vercel_ai_gateway_configure,
    model as vercel_ai_gateway_model,
    provider as vercel_ai_gateway_provider,
)