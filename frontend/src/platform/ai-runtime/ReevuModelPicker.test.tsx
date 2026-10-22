/**
 * @vitest-environment jsdom
 */

import { render, screen } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import { buildReevuChatStreamRequest, contextScopeLabel, REEVU_CONTEXT_WINDOW } from '@/platform/ai-runtime/reevu-chat-stream'
import { resolveReevuBackendStatus } from '@/platform/ai-runtime/reevu-backend-status'
import { ReevuModelPicker } from '@/platform/ai-runtime/ReevuModelPicker'

describe('chat-time model override (frontend-only slice)', () => {
  it('includes preferred_provider/user_model only when selected', () => {
    const base = buildReevuChatStreamRequest({
      message: 'hello',
      messages: [],
      pathname: '/reevu',
    })
    expect(base.preferred_provider).toBeUndefined()
    expect(base.user_model).toBeUndefined()

    const overridden = buildReevuChatStreamRequest({
      message: 'hello',
      messages: [],
      pathname: '/reevu',
      preferredProvider: 'google',
      userModel: 'gemini-flash-latest',
    })
    expect(overridden.preferred_provider).toBe('google')
    expect(overridden.user_model).toBe('gemini-flash-latest')
  })

  it('exposes configured providers from status for the picker', () => {
    const status = resolveReevuBackendStatus({
      active_provider: 'google',
      active_model: 'gemini-flash-latest',
      providers: {
        google: { available: true, configured: true, model: 'gemini-flash-latest' },
        openai: { available: false, configured: false, model: 'gpt-4.1-mini' },
      },
    })
    expect(status.reachable).toBe(true)
    expect(status.providers?.google.available).toBe(true)
    expect(status.providers?.google.model).toBe('gemini-flash-latest')
    expect(status.providers?.openai.available).toBe(false)
  })

  it('flags a persisted selection that rotted away upstream', () => {    const status = resolveReevuBackendStatus({
      active_provider: 'google',
      active_model: 'gemini-flash-latest',
      providers: {
        google: { available: true, configured: true, model: 'gemini-flash-latest' },
      },
    })
    render(
      <ReevuModelPicker
        status={status}
        selection={{ provider: 'openai', model: 'gpt-4.1-mini' }}
        onSelect={vi.fn()}
      />,
    )
    expect(screen.getByText(/unavailable/i)).toBeInTheDocument()
  })

  it('labels the visible context window honestly', () => {
    expect(contextScopeLabel(3)).toBeNull()
    expect(contextScopeLabel(REEVU_CONTEXT_WINDOW)).toBeNull()
    expect(contextScopeLabel(REEVU_CONTEXT_WINDOW + 1)).toBe(
      `Last ${REEVU_CONTEXT_WINDOW} of ${REEVU_CONTEXT_WINDOW + 1} messages sent as context`,
    )
  })
})
