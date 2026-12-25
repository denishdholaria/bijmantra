import { describe, expect, it, vi } from 'vitest'
import type { ApiClientCore } from '@/lib/api/core/client'
import { ChatService, ChatUsageSchema } from './chat'

const usage = {
  used: 2, limit: null, remaining: null, request_percentage_used: null,
  quota_authority: 'not_enforced',
  provider: { active_provider: 'ollama', active_model: 'qwen3:4b',
    active_provider_source: 'local_runtime', active_provider_source_label: 'Local Ollama runtime' },
  token_telemetry: { input_tokens: null, output_tokens: null, total_tokens: null,
    coverage_state: 'unavailable', coverage_message: 'Token accounting unavailable.' },
  attribution: { lane: { supported: false, value: null, reason: 'Not implemented.' },
    mission: { supported: false, value: null, reason: 'Not implemented.' } },
  soft_alert: { state: 'unavailable', threshold_basis: 'none', percent_used: null, message: 'No quota enforced.' },
}

describe('REEVU chat usage contract', () => {
  it('rejects empty success responses instead of trusting a TypeScript cast', () => {
    expect(ChatUsageSchema.safeParse({}).success).toBe(false)
    expect(ChatUsageSchema.safeParse({ used: 1, limit: 50 }).success).toBe(false)
  })

  it('supports honest unavailable token/quota telemetry', () => {
    expect(ChatUsageSchema.parse(usage).token_telemetry.total_tokens).toBeNull()
    expect(ChatUsageSchema.parse(usage).limit).toBeNull()
  })

  it('rejects invalid numeric telemetry', () => {
    expect(ChatUsageSchema.safeParse({ ...usage, used: -1 }).success).toBe(false)
    expect(ChatUsageSchema.safeParse({ ...usage, request_percentage_used: NaN }).success).toBe(false)
  })

  it('validates at the typed API client boundary', async () => {
    const get = vi.fn().mockResolvedValueOnce({}).mockResolvedValueOnce(usage)
    const service = new ChatService({ get } as unknown as ApiClientCore)
    await expect(service.getUsage()).rejects.toThrow()
    await expect(service.getUsage()).resolves.toMatchObject({ used: 2, provider: { active_provider: 'ollama' } })
    expect(get).toHaveBeenCalledWith('/api/v2/chat/usage')
  })
})
