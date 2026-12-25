/**
 * useReevuChat - Shared hook for REEVU AI chat functionality
 *
 * Consolidates all chat logic from legacy and REEVU chat UIs into a single
 * reusable hook. Both the FAB widget and full-page chat use this hook.
 */

import { useState, useEffect, useLayoutEffect, useCallback, useRef, type Dispatch, type SetStateAction } from 'react'
import { useLocation } from 'react-router-dom'
import { useAuthStore } from '@/platform/auth/auth'
import { ApiClientCore } from '@/lib/api/core/client'
import {
  loadReevuMessages,
  markReevuConversationRead,
} from './reevu-conversation-client'
import {
  mergeReevuMessagePage,
} from './reevu-message-state'
import type { ReevuMessageState } from './reevu-message-state'
import { useWorkspaceStore } from '@/platform/workspace/workspaceStore'
import {
  createUnreachableReevuBackendStatus,
  getEffectiveReevuBackend,
  getReevuProviderDisplayName,
  requestReevuBackendStatusCached,
  requestReevuBackendStatus,
} from '@/lib/reevu-backend-status'
import {
  buildReevuChatStreamRequest,
  type ReevuPlanExecutionSummary,
  type ReevuRetrievalAudit,
  type ReevuRunEvent,
  readReevuStreamEvents,
} from '@/lib/reevu-chat-stream'
import type { ReevuTaskContextAttachment, ReevuTaskContextOverride } from '@/lib/reevu-task-context'
import {
  defaultReevuConfig,
  loadStoredReevuConfig,
  persistReevuConfig,
} from '@/lib/reevu-local-state'
import {
  appendReevuAssistantError,
  createPendingReevuAssistantMessage,
  createReevuSystemMessage,
  createReevuUserMessage,
  finalizeReevuAssistantMessage,
  patchReevuAssistantChunk,
  patchReevuAssistantEvidence,
  patchReevuAssistantProposal,
  patchReevuAssistantRunEvent,
  patchReevuAssistantSafeFailure,
} from '@/lib/reevu-message-state'
import { useReevuTaskContextStore } from '@/platform/ai-runtime/reevuTaskContextStore'
import { reusableMessages, useReevuThreadStore } from '@/platform/ai-runtime/reevuThreadStore'
import { MAX_ATTACHMENTS, pendingAttachment, readAttachment, fitAttachmentPreviews, type ReevuAttachment } from './reevu-attachments'
export type { ReevuAttachment } from './reevu-attachments'
import { discoverTools, noTools, type ToolPlan, type ToolSpec, type ToolResult } from './reevu-agent'
import { useReevuVoice } from './useReevuVoice'
import type { EvidenceEnvelope } from '@/components/ai/EvidenceTraceCard'
import type { ReevuSafeFailure } from '@/lib/reevu-safe-failure'
import type { ReevuAgentMode, ReevuAttachmentSummary } from '@/lib/reevu-ui-context'
export type { EffectiveBackend, ReevuBackendStatus } from '@/lib/reevu-backend-status'
export type { ReevuAgentMode, ReevuAttachmentSummary } from '@/lib/reevu-ui-context'
import type { ReevuBackendStatus } from '@/lib/reevu-backend-status'
import type { ReevuConfig } from '@/lib/reevu-local-state'

// ============================================
// TYPES
// ============================================

export interface ReevuMessage {
  id: string
  role: 'user' | 'assistant' | 'system'
  content: string
  timestamp: Date
  metadata?: {
    sources?: ReevuSource[]
    provider?: string
    model?: string
    proposal?: {
      id: number
      title: string
      status: string
      description: string
    }
    evidence_envelope?: EvidenceEnvelope
    retrieval_audit?: ReevuRetrievalAudit
    plan_execution_summary?: ReevuPlanExecutionSummary
    safe_failure?: ReevuSafeFailure
    attachments?: ReevuAttachmentSummary[]
    agent_mode?: ReevuAgentMode
    run_events?: ReevuRunEvent[]
    tool_results?: ToolResult[]
    request_only?: boolean
  }
}

export interface ReevuSource {
  doc_id: string
  doc_type: string
  title: string | null
  similarity: number
}

export type AIMode = 'cloud'

// ============================================
// CONSTANTS
// ============================================

const INITIAL_MESSAGE: ReevuMessage = {
  id: '1',
  role: 'assistant',
  content: 'Hello! 🙏 Welcome to our conversation about plant breeding and agricultural research. I\'m REEVU.',
  timestamp: new Date()
}

const CHAT_CLEARED_MESSAGE = 'Chat cleared. How can I help you?'

const EMPTY_REEVU_MESSAGES: ReevuMessage[] = []

export function isReevuGreeting(message: ReevuMessage): boolean {
  return message.role === 'assistant' && !message.metadata &&
    (message.id === INITIAL_MESSAGE.id || message.content === CHAT_CLEARED_MESSAGE)
}

const INITIAL_BACKEND_STATUS = createUnreachableReevuBackendStatus(false)
const AGENT_MODE_LABELS: Record<ReevuAgentMode, string> = {
  auto: 'Auto',
  research: 'Research',
  compare: 'Compare',
  validate: 'Validate',
}

function summarizeAttachments(attachments: ReevuAttachment[]): ReevuAttachmentSummary[] {
  // Thread history is persisted locally. File contents belong only to this request.
  return attachments.map(({ id, name, size, mime_type }) => ({ id, name, size, mime_type }))
}

function buildAttachmentContext(attachments: ReevuAttachment[]): ReevuTaskContextAttachment[] {
  return attachments.map(attachment => ({
    kind: 'uploaded_file',
    entity_id: attachment.id,
    label: attachment.name,
    metadata: {
      file_name: attachment.name,
      size_bytes: attachment.size,
      mime_type: attachment.mime_type,
      content_preview: attachment.preview,
      preview_truncated: attachment.preview_truncated ?? false,
      context_authority: 'user_attached_file',
      ingestion_status: attachment.status,
      ingestion_note: attachment.reason,
    },
  }))
}

function buildAgentModeContext(agentMode: ReevuAgentMode): ReevuTaskContextAttachment {
  return {
    kind: 'reevu_agent_mode',
    entity_id: agentMode,
    label: AGENT_MODE_LABELS[agentMode],
    metadata: {
      context_authority: 'ui_instruction',
      instruction: agentMode === 'auto'
        ? 'Let REEVU choose the safest route for this question.'
        : `Use ${AGENT_MODE_LABELS[agentMode].toLowerCase()} mode as a UI-level planning hint; do not treat this hint as evidence authority.`,
    },
  }
}

function composeTaskContextOverride({
  routeTaskContextOverride,
  agentMode,
  attachments,
}: {
  routeTaskContextOverride?: ReevuTaskContextOverride | null
  agentMode: ReevuAgentMode
  attachments: ReevuAttachment[]
}): ReevuTaskContextOverride {
  const uiAttachedContext = [
    buildAgentModeContext(agentMode),
    ...buildAttachmentContext(attachments),
  ]

  return {
    ...routeTaskContextOverride,
    active_filters: {
      ...(routeTaskContextOverride?.active_filters ?? {}),
      reevu_agent_mode: agentMode,
      user_attached_file_count: attachments.length,
    },
    attached_context: [
      ...(routeTaskContextOverride?.attached_context ?? []),
      ...uiAttachedContext,
    ],
  }
}

interface ReevuRetryableTurn {
  assistantId: string
  body: string
  requestOnly: boolean
  scope: string
}

const RETRYABLE_CHAT_STATUSES = new Set([408, 429, 502, 503, 504])

let temporarySession = crypto.randomUUID()
useAuthStore.subscribe((state, previous) => {
  const previousOwner = accountScope(previous)
  if (state.token !== previous.token) temporarySession = crypto.randomUUID()
  if (previousOwner !== accountScope(state)) {
    // Logout and tenant changes can happen while neither chat surface is mounted.
    useReevuThreadStore.getState().closeScope()
    useReevuTaskContextStore.setState({ routeContexts: {} })
  }
})

function accountScope({ user, activeOrgId, authProvider, token }: ReturnType<typeof useAuthStore.getState>) {
  if (!token || !user?.id || !(activeOrgId || user.organization_id || user.tenant_id)) return 'temporary:' + temporarySession
  return JSON.stringify([authProvider, user.id, activeOrgId, user.organization_id, user.tenant_id])
}

// ============================================
// HOOK
// ============================================

export function useReevuChat({ autoScroll = true }: { autoScroll?: boolean } = {}) {
  const location = useLocation()
  const activeWorkspaceId = useWorkspaceStore(state => state.activeWorkspaceId)
  const routeTaskContextOverride = useReevuTaskContextStore(
    state => state.routeContexts[location.pathname],
  )

  // Runtime configuration (single path: backend chat stream)
  const [reevuConfig, setReevuConfig] = useState<ReevuConfig>(defaultReevuConfig)
  const [checkedStatus, setStatus] = useState<ReevuBackendStatus | null>(null)
  const status = checkedStatus ?? INITIAL_BACKEND_STATUS

  const account = useAuthStore(accountScope)
  const authToken = useAuthStore(state => state.token)
  useLayoutEffect(() => {
    useReevuThreadStore.getState().openScope(account, { ...INITIAL_MESSAGE, timestamp: new Date() })
  }, [account])

  const activeThreadId = useReevuThreadStore((state) => state.activeThreadId)
  const allThreads = useReevuThreadStore((state) => state.threads)
  const sameOwner = useReevuThreadStore(state => state.owner === account)
  const messages = useReevuThreadStore((state) => {
    if (state.owner !== account) return undefined
    const threadId = state.activeThreadId
    return threadId
      ? state.threads.find((thread) => thread.id === threadId)?.messages
      : undefined
  }) ?? EMPTY_REEVU_MESSAGES
  const setMessages: Dispatch<SetStateAction<ReevuMessage[]>> = useCallback((updater) => {
    const threadId = activeThreadId
    if (!threadId || useReevuThreadStore.getState().owner !== account) return
    useReevuThreadStore.getState().setThreadMessages(threadId, (previous) =>
      typeof updater === 'function'
        ? (updater as (previous: ReevuMessage[]) => ReevuMessage[])(previous)
        : updater,
    )
  }, [activeThreadId, account])
  const [reevuConversationId, setReevuConversationId] = useState<string | null>(null)
  const [reevuMessageCursor, setReevuMessageCursor] = useState<string | null>(null)
  const [isLoadingReevuHistory, setIsLoadingReevuHistory] = useState(false)

  const [input, setInput] = useState('')
  const [isProcessing, setIsProcessing] = useState(false)
  const sendInFlight = useRef(false)
  const [failedTurn, setFailedTurn] = useState<ReevuRetryableTurn | null>(null)
  const retryScope = JSON.stringify([account, activeWorkspaceId, location.pathname, location.search, activeThreadId])
  useEffect(() => setFailedTurn(null), [retryScope])
  const activeRequest = useRef<AbortController | null>(null)
  const [plan, setPlan] = useState<ToolPlan>(noTools)
  const [specs, setSpecs] = useState<ToolSpec[]>([])
  const [discoveryFailed, setDiscoveryFailed] = useState(false)
  const [catalogRevision, setCatalogRevision] = useState(0)
  const [requestError, setRequestError] = useState('')
  const allowTools = plan.calls.length === 0 && (plan.allowTools ?? Boolean(status.codex))
  useEffect(() => {
    setSpecs([])
    setDiscoveryFailed(false)
    if (!authToken || !status.agentRuntime) return
    const controller = new AbortController()
    void discoverTools(authToken, controller.signal).then(result => {
      if (!controller.signal.aborted) setSpecs(result)
    }).catch(() => {
      if (!controller.signal.aborted) setDiscoveryFailed(true)
    })
    return () => controller.abort()
  }, [authToken, status.agentRuntime, catalogRevision, account])
  const [agentMode, setAgentMode] = useState<ReevuAgentMode>('auto')
  const [pendingAttachments, setPendingAttachments] = useState<ReevuAttachment[]>([])
  const [selectedProvider, setSelectedProvider] = useState<string | null>(null)
  const [selectedModel, setSelectedModel] = useState<string | null>(null)

  const messagesEndRef = useRef<HTMLDivElement>(null)

  // Voice Hook
  const {
    isListening,
    transcript,
    startListening,
    stopListening,
    isSpeaking,
    speak,
    stopSpeaking,
    isSupported: isVoiceSupported,
    error: voiceError
  } = useReevuVoice({
    onTranscript: (text) => setInput(text)
  })

  useEffect(() => {
    setReevuConfig(loadStoredReevuConfig(undefined, error => {
      console.warn('[REEVU] Error loading AI config:', error)
    }))
  }, [])

  useLayoutEffect(() => {
    setSelectedProvider(null)
    setSelectedModel(null)
    if (account.startsWith('temporary:')) return
    try {
      const raw = localStorage.getItem(`reevu_selected_model_v1:${account}`)
      if (raw) {
        const parsed = JSON.parse(raw) as { provider?: unknown; model?: unknown }
        if (typeof parsed.provider === 'string') setSelectedProvider(parsed.provider)
        if (typeof parsed.model === 'string') setSelectedModel(parsed.model)
      }
    } catch {
      // selection persistence is best-effort
    }
  }, [account])

  const refreshStatus = useCallback(async (force = false) => {
    const token = useAuthStore.getState().token
    let next = force
      ? await requestReevuBackendStatus(fetch, token)
      : await requestReevuBackendStatusCached(fetch, token)
    const refreshedToken = useAuthStore.getState().token
    if (force && ((!next.reachable && !next.authRequired) ||
      (next.authRequired && refreshedToken && refreshedToken !== token))) {
      // Retry the read only. A generation request may already have reached the model.
      await new Promise<void>(resolve => setTimeout(resolve, 350))
      next = await requestReevuBackendStatus(fetch, useAuthStore.getState().token)
    }
    if (accountScope(useAuthStore.getState()) === account) setStatus(next)
    return next
  }, [account])

  // Check backend chat status on mount
  useEffect(() => {
    setStatus(null)
    void refreshStatus()
  }, [refreshStatus, authToken])

  const effectiveBackend = getEffectiveReevuBackend(status)

  // Auto-scroll to bottom
  useEffect(() => {
    if (autoScroll) messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' })
  }, [autoScroll, messages])

  const clearHistory = useCallback(() => {
    if (sendInFlight.current) return
    setFailedTurn(null)
    setMessages([{
      id: Date.now().toString(),
      role: 'assistant',
      content: CHAT_CLEARED_MESSAGE,
      timestamp: new Date()
    }])
  }, [setMessages])

  useLayoutEffect(() => {
    setPendingAttachments([])
    setInput('')
    setRequestError('')
    setPlan(noTools)
    setReevuConversationId(null)
    setReevuMessageCursor(null)
    return () => activeRequest.current?.abort()
  }, [account, activeThreadId, activeWorkspaceId])

  const createReevuThread = useCallback(() => {
    if (sendInFlight.current) return
    setInput('')
    setPendingAttachments([])
    return useReevuThreadStore.getState().createThread([{
      ...INITIAL_MESSAGE,
      id: Date.now().toString(),
      timestamp: new Date(),
    }])
  }, [])

  const switchReevuThread = useCallback((threadId: string) => {
    if (sendInFlight.current) return
    if (useReevuThreadStore.getState().activeThreadId === threadId) return
    setInput('')
    setPendingAttachments([])
    useReevuThreadStore.getState().switchThread(threadId)
  }, [])

  const deleteReevuThread = useCallback((threadId: string) => {
    if (sendInFlight.current) return
    setInput('')
    setPendingAttachments([])
    useReevuThreadStore.getState().deleteThread(threadId)
    if (!useReevuThreadStore.getState().activeThreadId) createReevuThread()
  }, [createReevuThread])

  const renameReevuThread = useCallback((threadId: string, title: string) => {
    useReevuThreadStore.getState().renameThread(threadId, title)
  }, [])

  const archiveReevuThread = useCallback((threadId: string) => {
    if (sendInFlight.current) return
    useReevuThreadStore.getState().archiveThread(threadId)
    if (!useReevuThreadStore.getState().activeThreadId) createReevuThread()
  }, [createReevuThread])

  const unarchiveReevuThread = useCallback((threadId: string) => {
    useReevuThreadStore.getState().unarchiveThread(threadId)
  }, [])

  const toReevuChatMessage = useCallback((message: ReevuMessageState): ReevuMessage => ({
    id: message.id,
    role: message.role,
    content: message.content,
    timestamp: message.timestamp,
    metadata: message.metadata as ReevuMessage['metadata'],
  }), [])

  const loadReevuConversationHistory = useCallback(async (conversationId: string, cursor: string | null = null) => {
    const token = useAuthStore.getState().token
    if (!token) return null

    setIsLoadingReevuHistory(true)
    try {
      const client = new ApiClientCore()
      client.setToken(token)
      const page = await loadReevuMessages(client, conversationId, {
        cursor: cursor ?? reevuMessageCursor,
        limit: 20,
      })

      if (accountScope(useAuthStore.getState()) !== account || useReevuThreadStore.getState().activeThreadId !== activeThreadId) return null
      setMessages(prev => {
        const base = cursor || reevuMessageCursor ? prev : []
        const merged = mergeReevuMessagePage(
          base.map(message => ({
            id: message.id,
            role: message.role,
            content: message.content,
            timestamp: message.timestamp,
            metadata: message.metadata as ReevuMessageState['metadata'],
          })),
          page,
        )
        return merged.map(toReevuChatMessage)
      })

      setReevuConversationId(conversationId)
      setReevuMessageCursor(page.nextCursor)
      void markReevuConversationRead(client, conversationId).catch((error) => { console.error('Failed to mark conversation read:', error) })

      return page
    } finally {
      setIsLoadingReevuHistory(false)
    }
  }, [reevuMessageCursor, toReevuChatMessage, setMessages, account, activeThreadId])

  // Chat-time model selection (all authenticated users; server stays authority).
  // Auto (null/null) means server routing default. Persisted per account and tenant.
  // Q8: recent-3 list for the picker.
  const setModelSelection = useCallback((provider: string | null, model: string | null) => {
    setSelectedProvider(provider)
    setSelectedModel(model)
    if (account.startsWith('temporary:')) return
    try {
      localStorage.setItem(`reevu_selected_model_v1:${account}`, JSON.stringify({ provider, model }))
      if (provider) {
        const raw = localStorage.getItem(`reevu_recent_models_v1:${account}`)
        const list = raw ? (JSON.parse(raw) as Array<{ provider: string; model: string | null }>) : []
        const next = [{ provider, model }, ...list.filter(entry => entry.provider !== provider || entry.model !== model)].slice(0, 3)
        localStorage.setItem(`reevu_recent_models_v1:${account}`, JSON.stringify(next))
      }
    } catch {
      // best-effort only
    }
  }, [account])
  // Update mode (kept for compatibility)
  const setAIMode = useCallback((mode: AIMode) => {
    const nextMode: ReevuConfig['mode'] = mode === 'cloud' ? 'managed' : 'managed'
    const updated = { ...reevuConfig, mode: nextMode }
    setReevuConfig(updated)
    persistReevuConfig(updated)
  }, [reevuConfig])

  const addAttachments = useCallback(async (files: FileList | File[]) => {
    const incoming = Array.from(files).slice(0, MAX_ATTACHMENTS - pendingAttachments.length)
    const drafts = incoming.map(pendingAttachment)
    setPendingAttachments(current => [...current, ...drafts].slice(0, MAX_ATTACHMENTS))
    for (const [index, file] of incoming.entries()) {
      const ready = await readAttachment(file, drafts[index])
      // A file removed during parsing or cleared by a thread switch stays removed.
      setPendingAttachments(current => current.map(item => item.id === ready.id ? ready : item))
    }
  }, [pendingAttachments.length])

  const removeAttachment = useCallback((attachmentId: string) => {
    setPendingAttachments(prev => prev.filter(attachment => attachment.id !== attachmentId))
  }, [])

  // Send message
  const runTurn = useCallback(async (
    text: string,
    onDispatched?: () => void,
    retry?: ReevuRetryableTurn,
  ) => {
    if (!retry && pendingAttachments.some(item => item.status === 'reading')) return
    const attachmentsToSend = pendingAttachments
    const attachmentSummaries = summarizeAttachments(attachmentsToSend)
    const selectedAgentMode = agentMode
    const direct = !retry && plan.calls.length > 0
    const requestOnly = retry?.requestOnly ?? (direct || attachmentsToSend.length > 0)
    const finalPrompt = text || (direct ? 'Run selected tools' :
      attachmentsToSend.length > 0
        ? 'Please analyze the attached context and explain what REEVU can safely infer.'
        : ''
    )

    if (sendInFlight.current || (!retry && !finalPrompt)) return
    const liveScope = () => JSON.stringify([
      accountScope(useAuthStore.getState()),
      useWorkspaceStore.getState().activeWorkspaceId,
      location.pathname,
      location.search,
      useReevuThreadStore.getState().activeThreadId,
    ])
    if (retry && retry.scope !== liveScope()) return

    sendInFlight.current = true
    setIsProcessing(true)
    setRequestError('')
    const controller = new AbortController()
    activeRequest.current = controller
    let assistantMsgId: string | null = null
    let retryableRequest: ReevuRetryableTurn | null = null
    let hasReceivedResult = false

    try {
      const latestStatus = await refreshStatus(true)
      const token = useAuthStore.getState().token
      if (liveScope() !== retryScope || controller.signal.aborted) return
      const latestEffectiveBackend = getEffectiveReevuBackend(latestStatus)
      if (!token || !latestEffectiveBackend.ready) {
        if (retry) return
        setFailedTurn(null)
        let detail = 'Ask the pilot administrator to configure an AI provider.'
        if (!token || latestStatus.authRequired) {
          detail = 'Sign in again to continue using REEVU.'
        } else if (latestStatus.accessDenied) {
          detail = 'Your account does not have access to REEVU. Contact the pilot administrator.'
        } else if (!latestStatus.reachable) {
          detail = 'The pilot could not reach REEVU. Try sending again in a moment.'
        } else if (latestStatus.providerConfigured) {
          detail = 'The configured AI provider is temporarily unavailable. Try sending again shortly.'
        }
        setMessages(prev => [...prev, createReevuSystemMessage({
          id: Date.now().toString(),
          content: `⚠️ **${token ? latestEffectiveBackend.name : 'Login required'}**\n\n${detail}${input.trim() || attachmentsToSend.length ? ' Your draft is still in the composer.' : ''}`,
          model: latestStatus.model || 'Server AI',
        })])
        return
      }

      // A send during discovery must not forward a draft to an unseen provider.
      if (!retry && !direct && latestStatus.agentRuntime &&
        (!status.agentRuntime || (plan.allowTools === undefined && Boolean(latestStatus.codex) !== allowTools))) {
        setRequestError('The available modes changed. Review the selected mode and send again.')
        return
      }
      if (!retry && (
        (direct && !latestStatus.agentRuntime) ||
        (allowTools && !latestStatus.codex) ||
        (!direct && !allowTools && latestStatus.agentRuntime && (!latestStatus.provider || latestStatus.provider === 'unconfigured'))
      )) {
        setRequestError('The selected mode is unavailable. Choose a tool or check the model settings.')
        return
      }

      const pendingId = retry?.assistantId ?? crypto.randomUUID()
      const providerName = allowTools ? 'Codex' : direct || latestEffectiveBackend.mode === 'deterministic'
        ? 'Deterministic REEVU tools'
        : getReevuProviderDisplayName(selectedProvider ?? latestStatus.provider, 'Managed backend')
      const pendingMessage = createPendingReevuAssistantMessage({
        id: pendingId,
        providerName,
        model: allowTools ? latestStatus.codexModel ?? 'Server default' : direct ? 'Tools' : selectedModel ?? latestStatus.model ?? 'auto',
      })

      const request = buildReevuChatStreamRequest({
        message: finalPrompt,
        messages: direct ? [] : reusableMessages(messages),
        pathname: location.pathname,
        search: location.search,
        activeWorkspaceId,
        preferredProvider: allowTools || direct ? null : selectedProvider,
        userModel: allowTools || direct ? null : selectedModel,
        images: attachmentsToSend.flatMap(attachment => attachment.image_data_url ? [attachment.image_data_url] : []),
        routeTaskContextOverride: composeTaskContextOverride({
          routeTaskContextOverride,
          agentMode: selectedAgentMode,
          attachments: attachmentsToSend,
        }),
      })
      if (attachmentsToSend.length) fitAttachmentPreviews(request)
      if (direct) request.tool_calls = plan.calls
      if (allowTools) request.allow_tools = true
      if (direct || allowTools) {
        request.task_context.files = attachmentsToSend.flatMap(file => file.toolFile ? [file.toolFile] : [])
      }
      const body = retry?.body ?? JSON.stringify(request)
      if (new Blob([body]).size > 12 * 1024 * 1024) {
        setRequestError('This request exceeds 12 MiB. Remove a file or reduce the data.')
        return
      }
      if (requestOnly) {
        pendingMessage.metadata = { ...pendingMessage.metadata, request_only: true }
      }

      setFailedTurn(null)
      assistantMsgId = pendingId
      if (retry) {
        setMessages(previous => previous.map(message => message.id === pendingId ? pendingMessage : message))
      } else {
        const userMessage = createReevuUserMessage({
          id: crypto.randomUUID(),
          content: finalPrompt,
          attachments: attachmentSummaries,
          agentMode: selectedAgentMode,
        })
        if (requestOnly) {
          userMessage.metadata = { ...userMessage.metadata, request_only: true }
        }
        setMessages(previous => [...previous, userMessage, pendingMessage])
        setPlan(current => current === plan ? { ...plan, calls: [] } : current)
        // Keep edits made while the server status was being checked.
        setInput(current => current === input ? '' : current)
        setPendingAttachments(current => current.filter(attachment => !attachmentsToSend.includes(attachment)))
        onDispatched?.()
      }

      if (retry || (!direct && !allowTools)) retryableRequest = { assistantId: pendingId, body, requestOnly, scope: retryScope }
      const endpoint = '/api/v2/chat/stream'
      const response = await fetch(endpoint, {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          ...(token ? { Authorization: `Bearer ${token}` } : {})
        },
        signal: controller.signal,
        body
      })

      if (!response.ok || !response.body) {
        if (!RETRYABLE_CHAT_STATUSES.has(response.status)) retryableRequest = null
        const errorText = await response.text()
        throw new Error(`Chat error: ${response.status} - ${errorText}`)
      }

      let fullContent = ''
      let actualProvider = providerName
      let actualModel = pendingMessage.metadata?.model || 'unknown'
      let handledSafeFailure = false

      for await (const event of readReevuStreamEvents(response.body)) {
        if (controller.signal.aborted || liveScope() !== retryScope) return
        if (event.type !== 'start' && event.type !== 'done' && event.type !== 'error') hasReceivedResult = true
        if (event.type === 'reevu_run') {
          setMessages(prev => patchReevuAssistantRunEvent(prev, {
            assistantMessageId: pendingId,
            provider: actualProvider,
            model: actualModel,
            runEvent: event,
          }))
        } else if (event.type === 'start') {
          actualProvider = event.provider || providerName
          actualModel = event.model || actualModel
        } else if (event.type === 'tool_result') {
          setMessages(previous => previous.map(message => message.id !== pendingId ? message : {
            ...message,
            metadata: {
              ...message.metadata,
              request_only: true,
              tool_results: [...(message.metadata?.tool_results ?? []), event],
            },
          }))
        } else if (event.type === 'chunk') {
          fullContent += event.content
          setMessages(prev => patchReevuAssistantChunk(prev, {
            assistantMessageId: pendingId,
            provider: actualProvider,
            model: actualModel,
            content: fullContent,
          }))
        } else if (event.type === 'proposal_created') {
          setMessages(prev => patchReevuAssistantProposal(prev, {
            assistantMessageId: pendingId,
            provider: actualProvider,
            model: actualModel,
            proposal: event.data,
          }))
        } else if (event.type === 'summary') {
          setMessages(prev => patchReevuAssistantEvidence(prev, {
            assistantMessageId: pendingId,
            provider: actualProvider,
            model: actualModel,
            evidenceEnvelope: event.evidence_envelope as EvidenceEnvelope,
            retrievalAudit: event.retrieval_audit,
            planExecutionSummary: event.plan_execution_summary,
          }))
        } else if (event.type === 'stage') {
          if (event.stage === 'policy_validation' && event.status === 'completed' && event.safe_failure) {
            setMessages(prev => patchReevuAssistantSafeFailure(prev, {
              assistantMessageId: pendingId,
              provider: actualProvider,
              model: actualModel,
              safeFailure: event.safe_failure!,
            }))
          }
        } else if (event.type === 'done') {
          break
        } else if (event.type === 'error') {
          if (event.safe_failure) {
            retryableRequest = null
            handledSafeFailure = true
            setMessages(prev => patchReevuAssistantSafeFailure(prev, {
              assistantMessageId: pendingId,
              provider: actualProvider,
              model: actualModel,
              safeFailure: event.safe_failure!,
            }))
            if (!fullContent) {
              setMessages(prev => finalizeReevuAssistantMessage(prev, {
                assistantMessageId: pendingId,
                provider: actualProvider,
                model: actualModel,
                content: '',
              }))
            }
            break
          }
          throw new Error(event.message || 'Stream error')
        }
      }

      if (!fullContent && !handledSafeFailure) {
        throw new Error('REEVU returned no answer')
      }

      // Final update with complete content
      if (!handledSafeFailure) {
        setMessages(prev => finalizeReevuAssistantMessage(prev, {
          assistantMessageId: pendingId,
          provider: actualProvider,
          model: actualModel,
          content: fullContent,
        }))
      }
    } catch (error) {
      if (controller.signal.aborted) {
        if (assistantMsgId) setMessages(messages => messages.map(message =>
          message.id === assistantMsgId ? { ...message, content: message.content || 'Response stopped.' } : message))
        return
      }
      if (retryableRequest && !hasReceivedResult && liveScope() === retryScope) {
        setFailedTurn(retryableRequest)
      }
      const failedId = assistantMsgId
      if (failedId !== null) {
        setMessages(prev => appendReevuAssistantError(
          prev,
          failedId,
          error instanceof Error ? error.message : 'Unknown error',
        ))
      }
    } finally {
      sendInFlight.current = false
      setIsProcessing(false)
      activeRequest.current = null
    }
  }, [input, pendingAttachments, agentMode, selectedProvider, selectedModel, messages, refreshStatus, location.pathname, location.search, activeWorkspaceId, routeTaskContextOverride, retryScope, setMessages, plan, allowTools, status.agentRuntime])

  const sendMessage = useCallback((context?: unknown, onDispatched?: () => void) => (
    runTurn(typeof context === 'string' && context ? context : input.trim(), onDispatched)
  ), [input, runTurn])

  const retryableTurn = failedTurn?.scope === retryScope && messages.at(-1)?.id === failedTurn.assistantId
    ? failedTurn
    : null
  const retryFailedTurn = useCallback(() => {
    if (retryableTurn) return runTurn('', undefined, retryableTurn)
  }, [retryableTurn, runTurn])

  return {
    // State
    messages,
    reevuConversationId,
    reevuMessageCursor,
    isLoadingReevuHistory,
    input,
    setInput,
    isProcessing,
    toolControls: {
      enabled: Boolean(status.agentRuntime),
      scope: retryScope,
      codex: Boolean(status.codex),
      advisory: Boolean(status.provider && status.provider !== 'unconfigured' && !status.templateOnly),
      plan,
      allowTools,
      setPlan,
      specs,
      discoveryFailed,
      retryDiscovery: () => setCatalogRevision(n => n + 1),
      requestError,
    },
    agentMode,
    setAgentMode,
    pendingAttachments,
    aiConfig: null,
    effectiveBackend,
    backendStatus: status,
    isCheckingStatus: checkedStatus === null,
    refreshStatus,
    modelOwner: account,
    selectedProvider,
    selectedModel,
    setModelSelection,
    messagesEndRef,

    // Threads (shared multi-thread store)
    threads: (sameOwner ? allThreads : []).filter((thread) => thread.status === 'regular'),
    archivedThreads: (sameOwner ? allThreads : []).filter((thread) => thread.status === 'archived'),
    activeThreadId,
    createReevuThread,
    switchReevuThread,
    renameReevuThread,
    archiveReevuThread,
    unarchiveReevuThread,
    deleteReevuThread,

    // Actions
    sendMessage,
    retryFailedTurn,
    retryMessageId: retryableTurn?.assistantId,
    stopResponse: () => activeRequest.current?.abort(),
    clearHistory,
    loadReevuConversationHistory,
    setAIMode,
    addAttachments,
    removeAttachment,

    // Voice
    voice: {
      isListening,
      transcript,
      startListening,
      stopListening,
      isSupported: isVoiceSupported,
      isSpeaking,
      speak,
      stopSpeaking,
      error: voiceError
    }
  }
}
