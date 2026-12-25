import { beforeEach, describe, expect, it, vi } from 'vitest'
import { act, renderHook } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'

import { useAuthStore } from '@/platform/auth/auth'
import { useWorkspaceStore } from '@/platform/workspace/workspaceStore'
import { useReevuThreadStore } from './reevuThreadStore'
import { useReevuChat } from './useReevuChat'

const { mockBackend } = vi.hoisted(() => ({ mockBackend: { ready: false, agent: false } }))
vi.mock('@/lib/reevu-backend-status', () => ({
  createUnreachableReevuBackendStatus: () => ({ ready: false, authRequired: false }),
  getEffectiveReevuBackend: () => ({ ready: mockBackend.ready, mode: 'cloud' }),
  getReevuProviderDisplayName: () => 'Managed backend',
  requestReevuBackendStatus: async () => ({ reachable: mockBackend.ready, advisoryOnly: !mockBackend.agent, agentRuntime: mockBackend.agent, codex: mockBackend.agent, provider: 'openai', model: 'test-model' }),
  requestReevuBackendStatusCached: async () => ({ ready: false, authRequired: false, agentRuntime: mockBackend.agent, codex: mockBackend.agent, provider: 'openai' }),
}))

const wrapper = ({ children }: { children: React.ReactNode }) => (
  <MemoryRouter>{children}</MemoryRouter>
)

const fetchMock = vi.fn()
vi.stubGlobal('fetch', fetchMock)

function okJson(body: unknown) {
  return { ok: true, status: 200, headers: { get: () => null }, json: async () => body, text: async () => JSON.stringify(body) }
}

beforeEach(() => {
  useReevuThreadStore.setState({ owner: '', threads: [], activeThreadId: null })
  useAuthStore.setState({ user: null, activeOrgId: null })
  localStorage.clear()
  fetchMock.mockReset()
  mockBackend.ready = false
  mockBackend.agent = false
})

describe('useReevuChat history integration', () => {
  it('exposes cursor-paginated history loading', () => {
    useAuthStore.setState({ token: null })
    useWorkspaceStore.setState({ activeWorkspaceId: null })

    const { result } = renderHook(() => useReevuChat(), { wrapper })

    expect(typeof result.current.loadReevuConversationHistory).toBe('function')
    expect(result.current.reevuConversationId).toBeNull()
    expect(result.current.reevuMessageCursor).toBeNull()
    expect(result.current.isLoadingReevuHistory).toBe(false)
  })

  it('loads and merges cursor-paginated REEVU history', async () => {
    useAuthStore.setState({ token: 'test-token' })
    useWorkspaceStore.setState({ activeWorkspaceId: null })
    fetchMock.mockResolvedValue(okJson(
      Array.from({ length: 20 }, (_, index) => ({
        id: `m${index + 1}`,
        conversation_id: 'c1',
        role: index % 2 === 0 ? 'user' : 'assistant',
        content: `message ${index + 1}`,
      })),
    ))

    const { result } = renderHook(() => useReevuChat(), { wrapper })

    await act(async () => {
      await result.current.loadReevuConversationHistory('c1')
    })

    expect(result.current.reevuConversationId).toBe('c1')
    expect(result.current.messages).toHaveLength(20)
    expect(result.current.messages[0]).toMatchObject({ id: 'm1', content: 'message 1' })
    expect(result.current.reevuMessageCursor).toBe('m20')
    expect(result.current.isLoadingReevuHistory).toBe(false)
  })
})

describe('useReevuChat advisory retry', () => {
  it('resends the original request once and retains the new draft', async () => {
    mockBackend.ready = true
    useAuthStore.setState({ token: 'test-token' })
    fetchMock.mockResolvedValueOnce(new Response('Provider unavailable', { status: 502 }))
    fetchMock.mockResolvedValueOnce(new Response('data: {"type":"chunk","content":"A working reply"}\n\n'))

    const { result } = renderHook(() => useReevuChat({ autoScroll: false }), { wrapper })
    await act(async () => {
      await result.current.addAttachments([new File(['plot,yield\nA,13'], 'trial.csv', { type: 'text/csv' })])
      result.current.setModelSelection('nvidia', 'test-model')
      result.current.setAgentMode('compare')
    })
    await act(async () => { await result.current.sendMessage('Compare these plots') })

    const failedId = result.current.retryMessageId
    expect(failedId).toBeTruthy()
    expect(JSON.parse(fetchMock.mock.calls[0][1].body).task_context.files).toBeUndefined()
    expect(JSON.parse(fetchMock.mock.calls[0][1].body)).toMatchObject({
      message: 'Compare these plots',
      preferred_provider: 'nvidia',
      task_context: { attached_context: expect.arrayContaining([expect.objectContaining({
        label: 'trial.csv',
        metadata: expect.objectContaining({ content_preview: 'plot,yield\nA,13', ingestion_status: 'ready' }),
      })]) },
    })

    const summary = result.current.messages.find(message => message.role === 'user')?.metadata?.attachments?.[0]
    expect(summary).toMatchObject({ name: 'trial.csv', mime_type: 'text/csv' })
    expect(summary).not.toHaveProperty('preview')

    act(() => result.current.setInput('My next question'))
    await act(async () => {
      await Promise.all([result.current.retryFailedTurn(), result.current.retryFailedTurn()])
    })

    expect(fetchMock).toHaveBeenCalledTimes(2)
    expect(fetchMock.mock.calls[1][1].body).toBe(fetchMock.mock.calls[0][1].body)
    expect(result.current.messages.filter(message => message.role === 'user')).toHaveLength(1)
    expect(result.current.messages.at(-1)).toMatchObject({ id: failedId, content: 'A working reply', metadata: { request_only: true } })
    expect(result.current.retryMessageId).toBeUndefined()
    expect(result.current.input).toBe('My next question')
  })

  it('leaves non-retryable validation errors in the transcript', async () => {
    mockBackend.ready = true
    useAuthStore.setState({ token: 'test-token' })
    fetchMock.mockResolvedValueOnce(new Response('Too much context', { status: 400 }))

    const { result } = renderHook(() => useReevuChat(), { wrapper })
    await act(async () => { await result.current.sendMessage('Compare these plots') })
    await act(async () => { await result.current.retryFailedTurn() })

    expect(result.current.messages.at(-1)?.content).toContain('Too much context')
    expect(result.current.retryMessageId).toBeUndefined()
    expect(fetchMock).toHaveBeenCalledTimes(1)
  })
})

describe('REEVU runtime and request boundaries', () => {
  const csv = () => new File(['plot,yield\nA,13'], 'trial.csv', { type: 'text/csv' })
  const spec = { name: 'read_spreadsheet', description: 'Read rows', input_schema: { properties: { file_id: { type: 'string' } } } }
  const receipt = {
    type: 'tool_result', name: spec.name, request_id: 'req-1', duration_ms: 4, step: 1, result_sha256: 'a'.repeat(64),
    output: { value: 'Private result' },
    artifact: { file_name: 'report.txt', mime_type: 'text/plain', data_base64: 'QUJD' },
  }
  const requests = () => fetchMock.mock.calls.filter(([url]) => url === '/api/v2/chat/stream').map(([, init]) => JSON.parse(init.body))

  beforeEach(() => {
    mockBackend.ready = true
    mockBackend.agent = true
    useAuthStore.setState({
      token: 'test-token', activeOrgId: 'org-A',
      user: {
        id: 'alice', email: 'alice@example.com', full_name: 'Alice', organization_id: 1, tenant_id: 't1',
        is_demo: false, is_active: true, is_superuser: false,
      },
    })
    fetchMock.mockImplementation(async (url, init) => {
      if (url === '/api/v2/reevu/tools/specs') return okJson([spec])
      const request = JSON.parse(init.body)
      const events = request.allow_tools || request.tool_calls
        ? [receipt, { type: 'chunk', content: 'Private reply' }]
        : [{ type: 'chunk', content: 'Advisory answer' }]
      return new Response(events.map(event => 'data: ' + JSON.stringify(event) + '\n\n').join(''))
    })
  })

  it('uses the server agent by default and runs direct tools without chat history or a selected provider', async () => {
    const { result } = renderHook(() => useReevuChat({ autoScroll: false }), { wrapper })
    await act(async () => {
      result.current.setModelSelection('nvidia', 'test-model')
      await result.current.addAttachments([csv()])
    })
    expect(result.current.toolControls.specs).toEqual([spec])
    expect(fetchMock.mock.calls[0][1].headers.Authorization).toBe('Bearer test-token')
    await act(async () => { await result.current.sendMessage('Compare plots') })
    const [agent] = requests()
    expect(agent.allow_tools).toBe(true)
    expect(agent.preferred_provider).toBeUndefined()
    expect(agent.user_model).toBeUndefined()
    expect(agent.task_context.files).toEqual([{ id: expect.any(String), text: 'plot,yield\nA,13', truncated: false }])
    expect(result.current.messages.at(-1)?.metadata?.tool_results).toEqual([receipt])
    expect(result.current.pendingAttachments).toEqual([])
    await act(async () => { await result.current.addAttachments([csv()]) })
    const file_id = result.current.pendingAttachments[0].id
    const calls = [{ name: spec.name, arguments: { file_id, limit: 3 } }]
    act(() => result.current.toolControls.setPlan({ calls }))
    await act(async () => { await result.current.sendMessage() })
    expect(requests()[1]).toMatchObject({
      message: 'Run selected tools', tool_calls: calls, conversation_history: [], task_context: { files: [{ id: file_id }] },
    })
    expect(requests()[1].allow_tools).toBeUndefined()
    expect(requests()[1].preferred_provider).toBeUndefined()
    expect(requests()[1].user_model).toBeUndefined()
    act(() => result.current.toolControls.setPlan({ calls: [], allowTools: false }))
    await act(async () => { await result.current.sendMessage('Advisory question') })
    const advisory = requests()[2]
    expect(advisory.preferred_provider).toBe('nvidia')
    expect(advisory.task_context.files).toBeUndefined()
    expect(advisory.allow_tools).toBeUndefined()
    expect(advisory.tool_calls).toBeUndefined()
    expect(JSON.stringify(advisory)).not.toMatch(/Private|Compare plots|trial.csv|QUJD|Run selected tools/)
    act(() => useAuthStore.setState({ activeOrgId: 'org-B' }))
    expect(result.current.selectedProvider).toBeNull()
    expect(JSON.stringify(result.current.messages)).not.toMatch(/Private|Advisory/)
    expect(JSON.stringify(localStorage)).not.toMatch(/Private|Compare plots|trial.csv|QUJD|report.txt/)
    act(() => useAuthStore.setState({ activeOrgId: 'org-A' }))
    expect(result.current.selectedProvider).toBe('nvidia')
    expect(result.current.messages.at(-1)?.content).toBe('Advisory answer')
    expect(JSON.stringify(result.current.messages)).not.toContain('Private')
  })

  it('drops pending files and arguments on a thread change and private results on unmounted logout', async () => {
    const { result, unmount } = renderHook(() => useReevuChat({ autoScroll: false }), { wrapper })
    await act(async () => { await result.current.addAttachments([csv()]) })
    act(() => {
      result.current.toolControls.setPlan({ calls: [{ name: spec.name, arguments: { file_id: 'trial.csv' } }] })
      result.current.setInput('Draft')
    })
    act(() => { result.current.createReevuThread() })
    expect(result.current.input).toBe('')
    expect(result.current.pendingAttachments).toEqual([])
    expect(result.current.toolControls.plan.calls).toEqual([])
    await act(async () => { await result.current.sendMessage('List trials') })
    expect(result.current.messages.at(-1)?.metadata?.tool_results).toEqual([receipt])
    unmount()
    useAuthStore.setState({ token: null })
    expect(useReevuThreadStore.getState().threads).toEqual([])
    expect(JSON.stringify(localStorage)).not.toContain('Private')
  })

  it('retains the draft until a newly available mode is visible', async () => {
    const { result } = renderHook(() => useReevuChat({ autoScroll: false }), { wrapper })
    await act(async () => { await result.current.sendMessage('Read trials') })
    expect(requests()).toEqual([])
    expect(result.current.toolControls.requestError).toContain('Review')
  })

  it('does not silently downgrade an agent request to advisory chat', async () => {
    const { result } = renderHook(() => useReevuChat({ autoScroll: false }), { wrapper })
    await act(async () => { await result.current.addAttachments([csv()]) })
    mockBackend.agent = false
    await act(async () => { await result.current.sendMessage('List trials') })
    expect(requests()).toEqual([])
    expect(result.current.toolControls.requestError).toContain('unavailable')
    expect(result.current.pendingAttachments).toHaveLength(1)
  })
})
