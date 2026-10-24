"""Usage examples for the upgraded AI adapter system."""

from __future__ import annotations

import asyncio
from app.modules.ai.adapters import (
    # New provider packages
    openai_provider,
    anthropic_provider,
    google_provider,
    groq,
    together,
    openrouter,
    create_groq_provider,
    create_opencode_zen_provider,
    # Registry
    ProviderRegistry,
    create_all_adapters,
    # Protocols
    OpenAIChatProtocol,
    AnthropicMessagesProtocol,
)
from app.modules.ai.services.provider_types import LLMConfig, LLMProvider
from app.core.http_client import get_async_client


async def example_direct_model_usage():
    """Example: Using provider packages directly."""
    # OpenAI
    model = openai_provider.model("gpt-4o")
    result = await model.generate([{"role": "user", "content": "Hello!"}])
    print(f"OpenAI: {result.content}")

    # Anthropic
    model = anthropic_provider.model("claude-3-5-sonnet-20241022")
    result = await model.generate([{"role": "user", "content": "Hello!"}])
    print(f"Anthropic: {result.content}")

    # Google
    model = google_provider.model("gemini-1.5-pro")
    result = await model.generate([{"role": "user", "content": "Hello!"}])
    print(f"Google: {result.content}")

    # Groq (OpenAI-compatible)
    model = groq.model("llama-3.1-70b-versatile")
    result = await model.generate([{"role": "user", "content": "Hello!"}])
    print(f"Groq: {result.content}")


async def example_custom_configuration():
    """Example: Custom provider configuration."""
    # Custom OpenAI with different base URL
    custom_openai = openai_provider.configure(
        api_key="sk-custom...",
        base_url="https://custom-proxy.example.com/v1",
        organization="org-123",
    )
    model = custom_openai.model("gpt-4o")

    # Custom OpenAI-compatible provider
    custom_groq = create_groq_provider(api_key="gsk-custom...")
    model = custom_groq.model("mixtral-8x7b-32768")

    # OpenCode Zen with custom session
    zen = create_opencode_zen_provider(api_key="zen-key...")
    model = zen.model("big-pickle")


async def example_streaming():
    """Example: Streaming responses."""
    model = groq.model("llama-3.1-70b-versatile")

    async for chunk in model.stream([{"role": "user", "content": "Tell me a story"}]):
        print(chunk, end="", flush=True)
    print()


async def example_provider_registry():
    """Example: Using the upgraded provider registry."""
    registry = ProviderRegistry()

    # Get available providers
    available = registry.get_available()
    for config in available:
        print(f"Available: {config.provider.value} - {config.model}")

    # Create a model through registry
    model = registry.create_model(LLMProvider.GROQ)
    if model:
        result = await model.generate([{"role": "user", "content": "Hello!"}])
        print(f"Registry model: {result.content}")


async def example_backward_compatible():
    """Example: Using backward-compatible adapter layer."""
    registry = ProviderRegistry()

    # Create adapters that implement the old IProviderAdapter interface
    adapters = create_all_adapters(registry, get_async_client)

    # Use like old adapters
    groq_adapter = adapters.get(LLMProvider.GROQ)
    if groq_adapter:
        config = LLMConfig(
            provider=LLMProvider.GROQ,
            model="llama-3.1-70b-versatile",
            api_key="gsk-...",
            base_url="https://api.groq.com/openai/v1",
            available=True,
        )
        result = await groq_adapter.call([{"role": "user", "content": "Hello!"}], config)
        print(f"Legacy adapter: {result.content}")


async def example_protocol_direct():
    """Example: Using protocols directly for advanced control."""
    protocol = OpenAIChatProtocol(base_url="https://api.openai.com/v1")

    # Prepare request manually
    request = protocol.prepare_request(
        model="gpt-4o",
        messages=[{"role": "user", "content": "Hello!"}],
        config=LLMConfig(
            provider=LLMProvider.OPENAI,
            model="gpt-4o",
            api_key="sk-...",
        ),
        options={},
        auth_headers=protocol.build_auth_headers("sk-..."),
    )

    # Use with any HTTP client
    client = await get_async_client()
    response = await client.request(
        request.method,
        request.url,
        headers=request.headers,
        json=request.body,
    )

    if response.status_code == 200:
        result = protocol.parse_response(response.json())
        print(f"Protocol direct: {result.content}")


async def example_provider_options():
    """Example: Using provider-specific options."""
    from app.modules.ai.adapters.providers import AnthropicProviderOptions, OpenAIProviderOptions

    # Anthropic with thinking
    model = anthropic_provider.model(
        "claude-3-5-sonnet-20241022",
        AnthropicProviderOptions(thinking_budget=2000),
    )

    # OpenAI Responses API with reasoning
    model = openai_provider.responses(
        "o1-preview",
        OpenAIProviderOptions(reasoning_effort="high"),
    )


if __name__ == "__main__":
    asyncio.run(example_direct_model_usage())