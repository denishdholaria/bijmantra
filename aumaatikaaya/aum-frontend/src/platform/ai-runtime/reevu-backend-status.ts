type FetchLike = (input: RequestInfo | URL, init?: RequestInit) => Promise<Response>

export interface ReevuProviderOption {
  id: string
  available: boolean
  configured: boolean
  model?: string
  sourceLabel?: string
}

export interface ReevuBackendStatus {
  reachable: boolean
  provider?: string
  model?: string
  providerSource?: string
  providerSourceLabel?: string
  templateOnly?: boolean
  providerConfigured?: boolean
  deterministicToolsAvailable?: boolean
  deterministicToolCount?: number
  authRequired?: boolean
  accessDenied?: boolean
  providers?: Record<string, ReevuProviderOption>
  advisoryOnly?: boolean
  agentRuntime?: boolean
  codex?: boolean
  codexModel?: string
  codexProvider?: string
}

export interface EffectiveBackend {
  mode: 'cloud' | 'local' | 'deterministic' | 'none'
  name: string
  ready: boolean
}

interface ReevuBackendStatusRequestOptions {
  force?: boolean
  maxAgeMs?: number
}

interface ReevuStatusProviderState {
  available?: boolean
  configured?: boolean
  model?: string
  source_label?: string
  sourceLabel?: string
}

interface ReevuStatusPayload {
  capabilities?: { advisory_chat?: boolean; database_tools?: boolean; agent_runtime?: boolean; codex?: boolean }
  codex_model?: string | null
  codex_provider?: string | null
  active_provider?: string | null
  active_model?: string | null
  active_provider_source?: string
  active_provider_source_label?: string
  deterministic_tools_available?: boolean
  deterministic_tool_count?: number
  providers?: Record<string, ReevuStatusProviderState>
}

const REAL_PROVIDER_IDS = ['nvidia', 'opencode_zen', 'ollama', 'groq', 'google', 'huggingface', 'functiongemma', 'openai', 'anthropic'] as const

const PROVIDER_NAMES: Record<string, string> = {
  nvidia: 'NVIDIA NIM',
  opencode_zen: 'OpenCode Zen (Big Pickle)',
  ollama: 'Ollama (Local)',
  google: 'Google Gemini',
  openai: 'OpenAI',
  anthropic: 'Anthropic',
  groq: 'Groq',
  functiongemma: 'FunctionGemma',
  huggingface: 'HuggingFace Inference'
}

const DEFAULT_REEVU_STATUS_CACHE_MS = 5000

let lastStatusCache: { token: string | null | undefined; status: ReevuBackendStatus; timestamp: number } | null = null
let inflightStatusRequest: Promise<ReevuBackendStatus> | null = null
let inflightStatusToken: string | null | undefined = undefined

function isReevuStatusPayload(value: unknown): value is ReevuStatusPayload {
  return value !== null && typeof value === 'object' && 'active_provider' in value
}

export function createUnreachableReevuBackendStatus(authRequired = false): ReevuBackendStatus {
  return {
    reachable: false,
    authRequired
  }
}

export function resolveReevuBackendStatus(payload: unknown): ReevuBackendStatus {
  if (!isReevuStatusPayload(payload)) {
    return createUnreachableReevuBackendStatus(false)
  }

  const providers = (payload.providers || {}) as Record<string, ReevuStatusProviderState>
  const hasLiveProvider = REAL_PROVIDER_IDS.some(providerId => {
    const providerState = providers[providerId]
    return Boolean(providerState?.available)
  })
  const hasConfiguredProvider = REAL_PROVIDER_IDS.some(providerId => {
    const providerState = providers[providerId]
    return Boolean(providerState?.configured)
  })

  return {
    reachable: true,
    provider: payload.active_provider ?? undefined,
    ...(payload.capabilities ? {
      advisoryOnly: payload.capabilities.advisory_chat === true && payload.capabilities.database_tools === false && !payload.capabilities.agent_runtime,
      ...(payload.capabilities.agent_runtime ? { agentRuntime: true, codex: payload.capabilities.codex === true, codexProvider: payload.codex_provider ?? undefined, codexModel: payload.codex_model ?? undefined } : {}),
    } : {}),
    model: payload.active_model ?? undefined,
    providerSource: payload.active_provider_source,
    providerSourceLabel: payload.active_provider_source_label,
    templateOnly: payload.active_provider === 'template' && !hasLiveProvider,
    providerConfigured: hasConfiguredProvider,
    deterministicToolsAvailable: Boolean(payload.deterministic_tools_available),
    deterministicToolCount: typeof payload.deterministic_tool_count === 'number'
      ? payload.deterministic_tool_count
      : undefined,
    authRequired: false,
    providers: Object.fromEntries(
      Object.entries(providers).map(([id, state]) => [
        id,
        {
          id,
          available: Boolean(state?.available),
          configured: Boolean(state?.configured),
          model: typeof state?.model === 'string' ? state.model : undefined,
          sourceLabel: typeof state?.source_label === 'string'
            ? state.source_label
            : typeof state?.sourceLabel === 'string'
              ? state.sourceLabel
              : undefined,
        } satisfies ReevuProviderOption,
      ]),
    ),
  }
}

export function getEffectiveReevuBackend(status: ReevuBackendStatus): EffectiveBackend {
  if (status.authRequired) {
    return { mode: 'none', name: 'Authentication required', ready: false }
  }

  if (status.accessDenied) {
    return { mode: 'none', name: 'Access denied', ready: false }
  }

  if (!status.reachable) {
    return { mode: 'none', name: 'Managed backend unreachable', ready: false }
  }

  if (status.agentRuntime && status.codex) {
    return { mode: 'cloud', name: 'Codex agent', ready: true }
  }
  if (!status.provider || status.provider === 'unconfigured') {
    if (status.agentRuntime && status.deterministicToolsAvailable) {
      return { mode: 'deterministic', name: 'Tools only', ready: true }
    }
    return { mode: 'none', name: status.providerConfigured ? 'Configured AI provider unavailable' : 'No AI provider configured', ready: false }
  }

  if (status.templateOnly) {
    if (status.deterministicToolsAvailable) {
      return {
        mode: 'deterministic',
        name: 'Deterministic REEVU tools',
        ready: true
      }
    }

    return {
      mode: 'none',
      name: status.providerConfigured
        ? 'Managed backend in template fallback (provider unavailable)'
        : 'Managed backend in template fallback (no provider configured)',
      ready: false
    }
  }

  const providerName = getReevuProviderDisplayName(status.provider, 'Server AI')

  return {
    mode: status.provider === 'ollama' ? 'local' : 'cloud',
    name: `${providerName}${status.model ? ` · ${status.model}` : ''}${status.providerSourceLabel ? ` (${status.providerSourceLabel})` : ''}`,
    ready: true
  }
}

export function getReevuProviderDisplayName(provider?: string, fallback = 'Server AI'): string {
  if (!provider) {
    return fallback
  }

  return PROVIDER_NAMES[provider] || provider
}

function requestReevuBackendStatusUncached(fetcher: FetchLike, token?: string | null): Promise<ReevuBackendStatus> {
  return requestReevuBackendStatus(fetcher, token)
}

export function resetReevuBackendStatusRequestCache(): void {
  lastStatusCache = null
  inflightStatusRequest = null
  inflightStatusToken = undefined
}

export async function requestReevuBackendStatusCached(
  fetcher: FetchLike,
  token?: string | null,
  options: ReevuBackendStatusRequestOptions = {},
): Promise<ReevuBackendStatus> {
  const { force = false, maxAgeMs = DEFAULT_REEVU_STATUS_CACHE_MS } = options
  const now = Date.now()

  if (!force && lastStatusCache && lastStatusCache.token === token && now - lastStatusCache.timestamp <= maxAgeMs) {
    return lastStatusCache.status
  }

  if (!force && inflightStatusRequest && inflightStatusToken === token) {
    return inflightStatusRequest
  }

  inflightStatusToken = token
  inflightStatusRequest = requestReevuBackendStatusUncached(fetcher, token)
    .then(status => {
      lastStatusCache = {
        token,
        status,
        timestamp: Date.now(),
      }
      return status
    })
    .finally(() => {
      inflightStatusRequest = null
      inflightStatusToken = undefined
    })

  return inflightStatusRequest
}

export async function requestReevuBackendStatus(fetcher: FetchLike, token?: string | null): Promise<ReevuBackendStatus> {
  try {
    const response = await fetcher('/api/v2/chat/status', {
      headers: token ? { Authorization: `Bearer ${token}` } : {}
    })

    if (response.status === 401) {
      return createUnreachableReevuBackendStatus(true)
    }

    if (response.status === 403) {
      return { reachable: true, accessDenied: true }
    }

    if (!response.ok) {
      throw new Error(`Status ${response.status}`)
    }

    const payload = await response.json()
    return resolveReevuBackendStatus(payload)
  } catch {
    return createUnreachableReevuBackendStatus(false)
  }
}
