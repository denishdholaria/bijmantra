/**
 * useReevuChat - Shared hook for REEVU AI chat functionality
 *
 * Consolidates all chat logic from legacy and REEVU chat UIs into a single
 * reusable hook. Both the FAB widget and full-page chat use this hook.
 */

import { useState, useEffect, useCallback, useRef } from 'react'
import { useLocation } from 'react-router-dom'
import { useAuthStore } from '@/platform/auth/auth'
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
  clearStoredReevuMessages,
  defaultReevuConfig,
  loadStoredReevuConfig,
  loadStoredReevuMessages,
  persistReevuConfig,
  persistReevuMessages,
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
  }
}

export interface ReevuSource {
  doc_id: string
  doc_type: string
  title: string | null
  similarity: number
}

export type AIMode = 'cloud'

export interface ReevuAttachment extends ReevuAttachmentSummary {
  status: 'ready' | 'metadata_only'
}

// ============================================
// CONSTANTS
// ============================================

const INITIAL_MESSAGE: ReevuMessage = {
  id: '1',
  role: 'assistant',
  content: 'Hello! 🙏 Welcome to our conversation about plant breeding and agricultural research. I\'m REEVU.',
  timestamp: new Date()
}

const MAX_ATTACHMENTS = 6
const MAX_ATTACHMENT_PREVIEW_CHARS = 6000
const TEXT_ATTACHMENT_EXTENSIONS = new Set([
  'csv',
  'json',
  'md',
  'txt',
  'tsv',
  'yaml',
  'yml',
])

const AGENT_MODE_LABELS: Record<ReevuAgentMode, string> = {
  auto: 'Auto',
  research: 'Research',
  compare: 'Compare',
  validate: 'Validate',
}

function createAttachmentId(file: File): string {
  return `${file.name}-${file.size}-${file.lastModified}-${Math.random().toString(36).slice(2, 8)}`
}

function extensionForFile(fileName: string): string {
  return fileName.split('.').pop()?.toLowerCase() ?? ''
}

function canPreviewAttachment(file: File): boolean {
  if (file.type.startsWith('text/')) {
    return true
  }

  return TEXT_ATTACHMENT_EXTENSIONS.has(extensionForFile(file.name))
}

async function createReevuAttachment(file: File): Promise<ReevuAttachment> {
  if (!canPreviewAttachment(file)) {
    return {
      id: createAttachmentId(file),
      name: file.name,
      size: file.size,
      mime_type: file.type || 'application/octet-stream',
      status: 'metadata_only',
    }
  }

  const text = await file.text()
  const preview = text.slice(0, MAX_ATTACHMENT_PREVIEW_CHARS)

  return {
    id: createAttachmentId(file),
    name: file.name,
    size: file.size,
    mime_type: file.type || 'text/plain',
    preview,
    preview_truncated: text.length > preview.length,
    status: 'ready',
  }
}

function summarizeAttachments(attachments: ReevuAttachment[]): ReevuAttachmentSummary[] {
  return attachments.map(({ status: _status, ...attachment }) => attachment)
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

// ============================================
// HOOK
// ============================================

export function useReevuChat() {
  const location = useLocation()
  const activeWorkspaceId = useWorkspaceStore(state => state.activeWorkspaceId)
  const routeTaskContextOverride = useReevuTaskContextStore(
    state => state.routeContexts[location.pathname],
  )

  // Runtime configuration (single path: backend chat stream)
  const [reevuConfig, setReevuConfig] = useState<ReevuConfig>(defaultReevuConfig)
  const [status, setStatus] = useState<ReevuBackendStatus>(createUnreachableReevuBackendStatus(false))

  // Messages
  const [messages, setMessages] = useState<ReevuMessage[]>(() => loadStoredReevuMessages(
    { ...INITIAL_MESSAGE, timestamp: new Date() },
    undefined,
  ))

  const [input, setInput] = useState('')
  const [isProcessing, setIsProcessing] = useState(false)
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
    try {
      const raw = localStorage.getItem('reevu_selected_model_v1')
      if (raw) {
        const parsed = JSON.parse(raw) as { provider?: unknown; model?: unknown }
        if (typeof parsed.provider === 'string') setSelectedProvider(parsed.provider)
        if (typeof parsed.model === 'string') setSelectedModel(parsed.model)
      }
    } catch {
      // selection persistence is best-effort
    }
  }, [])

  const refreshStatus = useCallback(async (force = false) => {
    const token = useAuthStore.getState().token
    const next = force
      ? await requestReevuBackendStatus(fetch, token)
      : await requestReevuBackendStatusCached(fetch, token)
    setStatus(next)
    return next
  }, [])

  // Check backend chat status on mount
  useEffect(() => {
    void refreshStatus()
  }, [refreshStatus])

  const effectiveBackend = getEffectiveReevuBackend(status)

  // Save messages to localStorage
  useEffect(() => {
    try {
      persistReevuMessages(messages)
    } catch {
      // ignore localStorage write failures
    }
  }, [messages])

  // Auto-scroll to bottom
  useEffect(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' })
  }, [messages])

  // Clear history
  const clearHistory = useCallback(() => {
    setMessages([{
      id: Date.now().toString(),
      role: 'assistant',
      content: 'Chat cleared. How can I help you?',
      timestamp: new Date()
    }])
    clearStoredReevuMessages()
  }, [])

  // Chat-time model selection (all authenticated users; server stays authority).
  // Auto (null/null) means server routing default. Persisted per browser.
  // Q8: recent-3 list for the picker.
  const setModelSelection = useCallback((provider: string | null, model: string | null) => {
    setSelectedProvider(provider)
    setSelectedModel(model)
    try {
      localStorage.setItem('reevu_selected_model_v1', JSON.stringify({ provider, model }))
      if (provider) {
        const raw = localStorage.getItem('reevu_recent_models_v1')
        const list = raw ? (JSON.parse(raw) as Array<{ provider: string; model: string | null }>) : []
        const next = [{ provider, model }, ...list.filter(entry => entry.provider !== provider || entry.model !== model)].slice(0, 3)
        localStorage.setItem('reevu_recent_models_v1', JSON.stringify(next))
      }
    } catch {
      // best-effort only
    }
  }, [])
  // Update mode (kept for compatibility)
  const setAIMode = useCallback((mode: AIMode) => {
    const nextMode: ReevuConfig['mode'] = mode === 'cloud' ? 'managed' : 'managed'
    const updated = { ...reevuConfig, mode: nextMode }
    setReevuConfig(updated)
    persistReevuConfig(updated)
  }, [reevuConfig])

  const addAttachments = useCallback(async (files: FileList | File[]) => {
    const incomingFiles = Array.from(files).slice(0, MAX_ATTACHMENTS)
    if (incomingFiles.length === 0) {
      return
    }

    const nextAttachments = await Promise.all(incomingFiles.map(createReevuAttachment))
    setPendingAttachments(prev => [...prev, ...nextAttachments].slice(-MAX_ATTACHMENTS))
  }, [])

  const removeAttachment = useCallback((attachmentId: string) => {
    setPendingAttachments(prev => prev.filter(attachment => attachment.id !== attachmentId))
  }, [])

  // Send message
  const sendMessage = useCallback(async (context?: any) => {
    // Determine the message text to send
    const textToSend = context && typeof context === 'string' ? context : input.trim()
    const attachmentsToSend = pendingAttachments
    const attachmentSummaries = summarizeAttachments(attachmentsToSend)
    const selectedAgentMode = agentMode
    const finalPrompt = textToSend || (
      attachmentsToSend.length > 0
        ? 'Please analyze the attached context and explain what REEVU can safely infer.'
        : ''
    )

    if (!finalPrompt || isProcessing) return

    const userMessage: ReevuMessage = createReevuUserMessage({
      id: Date.now().toString(),
      content: finalPrompt,
      attachments: attachmentSummaries,
      agentMode: selectedAgentMode,
    })

    setMessages(prev => [...prev, userMessage])
    setInput('')
    setPendingAttachments([])

    const token = useAuthStore.getState().token
    if (!token) {
      setMessages(prev => [...prev, createReevuSystemMessage({
        id: (Date.now() + 1).toString(),
        content: '⚠️ **Login required**\n\nPlease sign in again. REEVU chat APIs require authentication.',
        model: 'Unauthorized',
      })])
      return
    }

    const latestStatus = await refreshStatus(true)
    if (latestStatus?.authRequired) {
      setMessages(prev => [...prev, createReevuSystemMessage({
        id: (Date.now() + 1).toString(),
        content: '⚠️ **Session expired**\n\nPlease sign in again to continue using REEVU.',
        model: 'Unauthorized',
      })])
      return
    }

    const latestEffectiveBackend = getEffectiveReevuBackend(latestStatus)

    if (!latestEffectiveBackend.ready) {
      setMessages(prev => [...prev, createReevuSystemMessage({
        id: (Date.now() + 1).toString(),
        content: '⚠️ **REEVU backend is not ready**\n\nREEVU cannot answer yet because neither deterministic tools nor a live provider are available for this credential.\n\nFix options:\n1) Confirm this user belongs to the expected organization\n2) Enable REEVU tools or configure a server-side provider in AI Settings',
        model: latestStatus.model || 'Not configured',
      })])
      return
    }

    setIsProcessing(true)

    // Add temporary assistant message for streaming
    const assistantMsgId = (Date.now() + 1).toString()
    const providerName = latestEffectiveBackend.mode === 'deterministic'
      ? 'Deterministic REEVU tools'
      : getReevuProviderDisplayName(selectedProvider ?? latestStatus.provider, 'Managed backend')
    setMessages(prev => [...prev, createPendingReevuAssistantMessage({
      id: assistantMsgId,
      providerName,
      model: selectedModel ?? latestStatus.model ?? 'auto',
    })])

    try {
      const requestBody = buildReevuChatStreamRequest({
        message: finalPrompt,
        messages,
        pathname: location.pathname,
        search: location.search,
        activeWorkspaceId,
        preferredProvider: selectedProvider,
        userModel: selectedModel,
        routeTaskContextOverride: composeTaskContextOverride({
          routeTaskContextOverride,
          agentMode: selectedAgentMode,
          attachments: attachmentsToSend,
        }),
      })

      const response = await fetch('/api/v2/chat/stream', {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          ...(token ? { Authorization: `Bearer ${token}` } : {})
        },
        body: JSON.stringify(requestBody)
      })

      if (!response.ok || !response.body) {
        const errorText = await response.text()
        throw new Error(`Chat error: ${response.status} - ${errorText}`)
      }

      let fullContent = ''
      let actualProvider = providerName
      let actualModel = latestStatus.model || 'unknown'
      let handledSafeFailure = false

      for await (const event of readReevuStreamEvents(response.body)) {
        if (event.type === 'reevu_run') {
          setMessages(prev => patchReevuAssistantRunEvent(prev, {
            assistantMessageId: assistantMsgId,
            provider: actualProvider,
            model: actualModel,
            runEvent: event,
          }))
        } else if (event.type === 'start') {
          actualProvider = event.provider || providerName
          actualModel = event.model || actualModel
        } else if (event.type === 'chunk') {
          fullContent += event.content
          setMessages(prev => patchReevuAssistantChunk(prev, {
            assistantMessageId: assistantMsgId,
            provider: actualProvider,
            model: actualModel,
            content: fullContent,
          }))
        } else if (event.type === 'proposal_created') {
          setMessages(prev => patchReevuAssistantProposal(prev, {
            assistantMessageId: assistantMsgId,
            provider: actualProvider,
            model: actualModel,
            proposal: event.data,
          }))
        } else if (event.type === 'summary') {
          setMessages(prev => patchReevuAssistantEvidence(prev, {
            assistantMessageId: assistantMsgId,
            provider: actualProvider,
            model: actualModel,
            evidenceEnvelope: event.evidence_envelope as EvidenceEnvelope,
            retrievalAudit: event.retrieval_audit,
            planExecutionSummary: event.plan_execution_summary,
          }))
        } else if (event.type === 'stage') {
          if (event.stage === 'policy_validation' && event.status === 'completed' && event.safe_failure) {
            setMessages(prev => patchReevuAssistantSafeFailure(prev, {
              assistantMessageId: assistantMsgId,
              provider: actualProvider,
              model: actualModel,
              safeFailure: event.safe_failure!,
            }))
          }
        } else if (event.type === 'error') {
          if (event.safe_failure) {
            handledSafeFailure = true
            setMessages(prev => patchReevuAssistantSafeFailure(prev, {
              assistantMessageId: assistantMsgId,
              provider: actualProvider,
              model: actualModel,
              safeFailure: event.safe_failure!,
            }))
            if (!fullContent) {
              setMessages(prev => finalizeReevuAssistantMessage(prev, {
                assistantMessageId: assistantMsgId,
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

      // Final update with complete content
      if (!handledSafeFailure) {
        setMessages(prev => finalizeReevuAssistantMessage(prev, {
          assistantMessageId: assistantMsgId,
          provider: actualProvider,
          model: actualModel,
          content: fullContent,
        }))
      }
    } catch (error) {
      console.error('[REEVU] Chat error:', error)
      setMessages(prev => appendReevuAssistantError(
        prev,
        assistantMsgId,
        error instanceof Error ? error.message : 'Unknown error',
      ))
    } finally {
      setIsProcessing(false)
    }
  }, [input, pendingAttachments, agentMode, selectedProvider, selectedModel, isProcessing, messages, status, effectiveBackend, refreshStatus, location.pathname, location.search, activeWorkspaceId, routeTaskContextOverride])

  return {
    // State
    messages,
    input,
    setInput,
    isProcessing,
    agentMode,
    setAgentMode,
    pendingAttachments,
    aiConfig: null,
    effectiveBackend,
    backendStatus: status,
    selectedProvider,
    selectedModel,
    setModelSelection,
    messagesEndRef,

    // Actions
    sendMessage,
    clearHistory,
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
