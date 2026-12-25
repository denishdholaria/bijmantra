import { beforeEach, describe, expect, it, vi } from 'vitest'

import {
  createUnreachableReevuBackendStatus,
  getEffectiveReevuBackend,
  requestReevuBackendStatusCached,
  requestReevuBackendStatus,
  resetReevuBackendStatusRequestCache,
  resolveReevuBackendStatus,
} from './reevu-backend-status'
import { DEFAULT_REEVU_BYOK_MODEL } from './ai-model-catalog'

describe('requestReevuBackendStatusCached', () => {
  beforeEach(() => {
    resetReevuBackendStatusRequestCache()
  })

  it('reuses an inflight request for the same token', async () => {
    const fetcher = vi.fn().mockImplementation(async () => {
      await Promise.resolve()
      return {
        status: 200,
        ok: true,
        json: vi.fn().mockResolvedValue({
          active_provider: 'google',
          active_model: DEFAULT_REEVU_BYOK_MODEL,
          providers: { google: { available: true } },
        }),
      }
    })

    const [first, second] = await Promise.all([
      requestReevuBackendStatusCached(fetcher, 'token'),
      requestReevuBackendStatusCached(fetcher, 'token'),
    ])

    expect(first).toEqual(second)
    expect(fetcher).toHaveBeenCalledTimes(1)
  })

  it('returns cached status within the max age window and bypasses it when forced', async () => {
    const fetcher = vi.fn()
      .mockResolvedValueOnce({
        status: 200,
        ok: true,
        json: vi.fn().mockResolvedValue({
          active_provider: 'google',
          active_model: DEFAULT_REEVU_BYOK_MODEL,
          providers: { google: { available: true } },
        }),
      })
      .mockResolvedValueOnce({
        status: 200,
        ok: true,
        json: vi.fn().mockResolvedValue({
          active_provider: 'groq',
          active_model: 'llama',
          providers: { groq: { available: true } },
        }),
      })

    const initial = await requestReevuBackendStatusCached(fetcher, 'token', { maxAgeMs: 10000 })
    const cached = await requestReevuBackendStatusCached(fetcher, 'token', { maxAgeMs: 10000 })
    const forced = await requestReevuBackendStatusCached(fetcher, 'token', { force: true, maxAgeMs: 10000 })

    expect(initial.provider).toBe('google')
    expect(cached.provider).toBe('google')
    expect(forced.provider).toBe('groq')
    expect(fetcher).toHaveBeenCalledTimes(2)
  })
})

describe('resolveReevuBackendStatus', () => {
  it('recognizes hosted NVIDIA NIM without implying local inference', () => {
    const status = resolveReevuBackendStatus({
      active_provider: 'nvidia', active_model: 'nvidia/nemotron-3.5-super-vl-120b-a12b',
      providers: { nvidia: { configured: true, available: true } },
    })
    expect(status.providerConfigured).toBe(true)
    expect(getEffectiveReevuBackend(status)).toMatchObject({ mode: 'cloud', ready: true })
    expect(getEffectiveReevuBackend(status).name).toContain('NVIDIA NIM')
  })

  it('does not mark an empty success response as an AI-ready backend', () => {
    expect(getEffectiveReevuBackend(resolveReevuBackendStatus({})).ready).toBe(false)
  })

  it('shows an explicit unconfigured state and advisory capability limits', () => {
    const status = resolveReevuBackendStatus({ active_provider: null, active_model: null, providers: {},
      capabilities: { advisory_chat: true, database_tools: false } })
    expect(status.advisoryOnly).toBe(true)
    expect(getEffectiveReevuBackend(status)).toEqual({ mode: 'none', name: 'No AI provider configured', ready: false })
  })

  it('marks template-only backends as not AI-ready when no real provider is configured', () => {
    expect(resolveReevuBackendStatus({
      active_provider: 'template',
      active_model: 'fallback',
      providers: {
        template: { available: true },
      },
    })).toEqual({
      reachable: true,
      provider: 'template',
      model: 'fallback',
      providerSource: undefined,
      providerSourceLabel: undefined,
      templateOnly: true,
      providerConfigured: false,
      deterministicToolsAvailable: false,
      deterministicToolCount: undefined,
      authRequired: false,
      providers: {
        template: { id: 'template', available: true, configured: false, model: undefined, sourceLabel: undefined },
      },
    })
  })

  it('keeps configured-but-unavailable providers in template-only mode', () => {
    expect(resolveReevuBackendStatus({
      active_provider: 'template',
      active_model: 'fallback',
      providers: {
        google: { configured: true },
      },
    })).toEqual({
      reachable: true,
      provider: 'template',
      model: 'fallback',
      providerSource: undefined,
      providerSourceLabel: undefined,
      templateOnly: true,
      providerConfigured: true,
      deterministicToolsAvailable: false,
      deterministicToolCount: undefined,
      authRequired: false,
      providers: {
        google: { id: 'google', available: false, configured: true, model: undefined, sourceLabel: undefined },
      },
    })
  })

  it('exposes agent and direct tools without a live advisory provider', () => {
    const payload = {
      active_provider: null, providers: {}, deterministic_tools_available: true, deterministic_tool_count: 7,
      capabilities: { advisory_chat: true, database_tools: false, agent_runtime: true, codex: false },
    }
    const direct = resolveReevuBackendStatus(payload)
    expect(getEffectiveReevuBackend(direct)).toMatchObject({ ready: true, mode: 'deterministic' })
    const agent = resolveReevuBackendStatus({
      ...payload, codex_model: 'test', codex_provider: 'configured', capabilities: { ...payload.capabilities, codex: true },
    })
    expect(agent).toMatchObject({ codex: true, codexModel: 'test', codexProvider: 'configured', advisoryOnly: false })
    expect(getEffectiveReevuBackend(agent)).toMatchObject({ ready: true, name: 'Codex agent' })
  })

  it('captures deterministic tool readiness separately from live LLM availability', () => {
    expect(resolveReevuBackendStatus({
      active_provider: 'template',
      active_model: 'fallback',
      deterministic_tools_available: true,
      deterministic_tool_count: 27,
      providers: {
        ollama: { configured: true, available: false },
        template: { available: true },
      },
    })).toEqual({
      reachable: true,
      provider: 'template',
      model: 'fallback',
      providerSource: undefined,
      providerSourceLabel: undefined,
      templateOnly: true,
      providerConfigured: true,
      deterministicToolsAvailable: true,
      deterministicToolCount: 27,
      authRequired: false,
      providers: {
        ollama: { id: 'ollama', available: false, configured: true, model: undefined, sourceLabel: undefined },
        template: { id: 'template', available: true, configured: false, model: undefined, sourceLabel: undefined },
      },
    })
  })

  it('preserves runtime provider source details when available', () => {
    expect(resolveReevuBackendStatus({
      active_provider: 'google',
      active_model: DEFAULT_REEVU_BYOK_MODEL,
      active_provider_source: 'server_env',
      active_provider_source_label: 'Server env key',
      providers: {
        google: { available: true },
      },
    })).toEqual({
      reachable: true,
      provider: 'google',
      model: DEFAULT_REEVU_BYOK_MODEL,
      providerSource: 'server_env',
      providerSourceLabel: 'Server env key',
      templateOnly: false,
      providerConfigured: false,
      deterministicToolsAvailable: false,
      deterministicToolCount: undefined,
      authRequired: false,
      providers: {
        google: { id: 'google', available: true, configured: false, model: undefined, sourceLabel: undefined },
      },
    })
  })

  it('treats ollama as a real provider instead of template-only fallback', () => {
    expect(resolveReevuBackendStatus({
      active_provider: 'ollama',
      active_model: 'llama3.2:3b',
      active_provider_source: 'local_runtime',
      active_provider_source_label: 'Local Ollama host',
      providers: {
        ollama: { available: true },
      },
    })).toEqual({
      reachable: true,
      provider: 'ollama',
      model: 'llama3.2:3b',
      providerSource: 'local_runtime',
      providerSourceLabel: 'Local Ollama host',
      templateOnly: false,
      providerConfigured: false,
      deterministicToolsAvailable: false,
      deterministicToolCount: undefined,
      authRequired: false,
      providers: {
        ollama: { id: 'ollama', available: true, configured: false, model: undefined, sourceLabel: undefined },
      },
    })
  })
})

describe('getEffectiveReevuBackend', () => {
  it('returns a blocked backend for auth-required status', () => {
    expect(getEffectiveReevuBackend(createUnreachableReevuBackendStatus(true))).toEqual({
      mode: 'none',
      name: 'Authentication required',
      ready: false,
    })
  })

  it('formats provider and model names for ready backends', () => {
    expect(getEffectiveReevuBackend({
      reachable: true,
      provider: 'google',
      model: DEFAULT_REEVU_BYOK_MODEL,
      providerSource: 'server_env',
      providerSourceLabel: 'Server env key',
      templateOnly: false,
      authRequired: false,
    })).toEqual({
      mode: 'cloud',
      name: `Google Gemini · ${DEFAULT_REEVU_BYOK_MODEL} (Server env key)`,
      ready: true,
    })
  })

  it('formats human-readable names for extended managed providers', () => {
    expect(getEffectiveReevuBackend({
      reachable: true,
      provider: 'huggingface',
      model: 'mistralai/Mistral-7B-Instruct-v0.2',
      providerSource: 'server_env',
      providerSourceLabel: 'Server env key',
      templateOnly: false,
      authRequired: false,
    })).toEqual({
      mode: 'cloud',
      name: 'HuggingFace Inference · mistralai/Mistral-7B-Instruct-v0.2 (Server env key)',
      ready: true,
    })
  })

  it('reports ollama as a local backend when selected', () => {
    expect(getEffectiveReevuBackend({
      reachable: true,
      provider: 'ollama',
      model: 'llama3.2:3b',
      providerSource: 'local_runtime',
      providerSourceLabel: 'Local Ollama host',
      templateOnly: false,
      authRequired: false,
    })).toEqual({
      mode: 'local',
      name: 'Ollama (Local) · llama3.2:3b (Local Ollama host)',
      ready: true,
    })
  })

  it('allows deterministic database tools when no live LLM provider is available', () => {
    expect(getEffectiveReevuBackend({
      reachable: true,
      provider: 'template',
      model: 'template-v1',
      templateOnly: true,
      providerConfigured: true,
      deterministicToolsAvailable: true,
      deterministicToolCount: 27,
      authRequired: false,
    })).toEqual({
      mode: 'deterministic',
      name: 'Deterministic REEVU tools',
      ready: true,
    })
  })

  it('blocks template fallback when neither live LLM nor deterministic tools are available', () => {
    expect(getEffectiveReevuBackend({
      reachable: true,
      provider: 'template',
      model: 'template-v1',
      templateOnly: true,
      providerConfigured: true,
      deterministicToolsAvailable: false,
      authRequired: false,
    })).toEqual({
      mode: 'none',
      name: 'Managed backend in template fallback (provider unavailable)',
      ready: false,
    })
  })
})

describe('requestReevuBackendStatus', () => {
  it('returns auth-required status for 401 responses', async () => {
    const fetcher = vi.fn().mockResolvedValue({
      status: 401,
      ok: false,
      json: vi.fn(),
    })

    await expect(requestReevuBackendStatus(fetcher, 'token')).resolves.toEqual({
      reachable: false,
      authRequired: true,
    })
  })

  it('returns unreachable status when the request fails', async () => {
    const fetcher = vi.fn().mockRejectedValue(new Error('offline'))

    await expect(requestReevuBackendStatus(fetcher)).resolves.toEqual({
      reachable: false,
      authRequired: false,
    })
  })
})
