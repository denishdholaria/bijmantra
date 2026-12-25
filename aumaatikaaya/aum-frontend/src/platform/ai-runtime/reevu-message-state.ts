import type { EvidenceEnvelope } from '@/components/ai/EvidenceTraceCard'
import type {
  ReevuPlanExecutionSummary,
  ReevuProposalSummary,
  ReevuRetrievalAudit,
  ReevuRunEvent,
} from '@/lib/reevu-chat-stream'
import { buildReevuSafeFailureMessage, type ReevuSafeFailure } from '@/lib/reevu-safe-failure'
import type { ReevuAgentMode, ReevuAttachmentSummary } from '@/lib/reevu-ui-context'
import type { ReevuBackendMessage } from './reevu-conversation-client'

export interface ReevuMessageState {
  id: string
  role: 'user' | 'assistant' | 'system'
  content: string
  timestamp: Date
  metadata?: {
    request_only?: boolean
    tool_results?: import('./reevu-agent').ToolResult[]
    provider?: string
    model?: string
    proposal?: ReevuProposalSummary
    evidence_envelope?: EvidenceEnvelope
    retrieval_audit?: ReevuRetrievalAudit
    plan_execution_summary?: ReevuPlanExecutionSummary
    safe_failure?: ReevuSafeFailure
    attachments?: ReevuAttachmentSummary[]
    agent_mode?: ReevuAgentMode
    run_events?: ReevuRunEvent[]
  }
}

interface CreateUserMessageOptions {
  id: string
  content: string
  attachments?: ReevuAttachmentSummary[]
  agentMode?: ReevuAgentMode
  timestamp?: Date
}

interface CreateSystemMessageOptions {
  id: string
  content: string
  provider?: string
  model?: string
  timestamp?: Date
}

interface CreatePendingAssistantMessageOptions {
  id: string
  providerName: string
  model?: string
  timestamp?: Date
}

interface PatchAssistantMessageOptions {
  assistantMessageId: string
  provider: string
  model: string
}

export function createReevuUserMessage({
  id,
  content,
  attachments,
  agentMode,
  timestamp = new Date(),
}: CreateUserMessageOptions): ReevuMessageState {
  return {
    id,
    role: 'user',
    content,
    timestamp,
    metadata: attachments?.length || agentMode
      ? {
          attachments,
          agent_mode: agentMode,
        }
      : undefined,
  }
}

export function createReevuSystemMessage({
  id,
  content,
  provider = 'System',
  model,
  timestamp = new Date(),
}: CreateSystemMessageOptions): ReevuMessageState {
  return {
    id,
    role: 'assistant',
    content,
    timestamp,
    metadata: {
      provider,
      model,
    },
  }
}

export function createPendingReevuAssistantMessage({
  id,
  providerName,
  model = 'auto',
  timestamp = new Date(),
}: CreatePendingAssistantMessageOptions): ReevuMessageState {
  return {
    id,
    role: 'assistant',
    content: '',
    timestamp,
    metadata: {
      provider: `Connecting to ${providerName}...`,
      model,
    },
  }
}

function patchAssistantMessage(
  messages: ReevuMessageState[],
  { assistantMessageId, provider, model }: PatchAssistantMessageOptions,
  patch: (message: ReevuMessageState) => ReevuMessageState,
): ReevuMessageState[] {
  return messages.map(message => {
    if (message.id !== assistantMessageId) {
      return message
    }

    return patch({
      ...message,
      metadata: {
        ...message.metadata,
        provider,
        model,
      },
    })
  })
}

export function patchReevuAssistantChunk(
  messages: ReevuMessageState[],
  options: PatchAssistantMessageOptions & { content: string },
): ReevuMessageState[] {
  return patchAssistantMessage(messages, options, message => ({
    ...message,
    content: options.content,
  }))
}

export function patchReevuAssistantProposal(
  messages: ReevuMessageState[],
  options: PatchAssistantMessageOptions & { proposal: ReevuProposalSummary },
): ReevuMessageState[] {
  return patchAssistantMessage(messages, options, message => ({
    ...message,
    metadata: {
      ...message.metadata,
      provider: options.provider,
      model: options.model,
      proposal: options.proposal,
    },
  }))
}

export function patchReevuAssistantEvidence(
  messages: ReevuMessageState[],
  options: PatchAssistantMessageOptions & {
    evidenceEnvelope: EvidenceEnvelope
    retrievalAudit?: ReevuRetrievalAudit
    planExecutionSummary?: ReevuPlanExecutionSummary
  },
): ReevuMessageState[] {
  return patchAssistantMessage(messages, options, message => ({
    ...message,
    metadata: {
      ...message.metadata,
      provider: options.provider,
      model: options.model,
      evidence_envelope: options.evidenceEnvelope,
      retrieval_audit: options.retrievalAudit,
      plan_execution_summary: options.planExecutionSummary,
    },
  }))
}

export function patchReevuAssistantSafeFailure(
  messages: ReevuMessageState[],
  options: PatchAssistantMessageOptions & { safeFailure: ReevuSafeFailure },
): ReevuMessageState[] {
  return patchAssistantMessage(messages, options, message => ({
    ...message,
    metadata: {
      ...message.metadata,
      provider: options.provider,
      model: options.model,
      safe_failure: options.safeFailure,
    },
  }))
}

export function patchReevuAssistantRunEvent(
  messages: ReevuMessageState[],
  options: PatchAssistantMessageOptions & { runEvent: ReevuRunEvent },
): ReevuMessageState[] {
  return patchAssistantMessage(messages, options, message => ({
    ...message,
    metadata: {
      ...message.metadata,
      provider: options.provider,
      model: options.model,
      run_events: [
        ...(message.metadata?.run_events ?? []),
        options.runEvent,
      ],
    },
  }))
}

export function finalizeReevuAssistantMessage(
  messages: ReevuMessageState[],
  options: PatchAssistantMessageOptions & { content: string },
): ReevuMessageState[] {
  return patchAssistantMessage(messages, options, message => {
    const fallbackContent = message.metadata?.safe_failure
      ? buildReevuSafeFailureMessage(message.metadata.safe_failure)
      : 'No response received.'

    return {
      ...message,
      content: options.content || fallbackContent,
    }
  })
}

export function appendReevuAssistantError(
  messages: ReevuMessageState[],
  assistantMessageId: string,
  errorMessage: string,
): ReevuMessageState[] {
  return messages.map(message =>
    message.id === assistantMessageId
      ? { ...message, content: `${message.content}\n\n[System Error: ${errorMessage}. Please check your connection.]` }
      : message,
  )
}

export function toReevuMessageState(message: ReevuBackendMessage): ReevuMessageState {
  return {
    id: message.id,
    role:
      message.role === 'assistant' || message.role === 'system'
        ? message.role
        : 'user',
    content: message.content,
    timestamp: new Date(),
  }
}

export function mergeReevuMessagePage(
  existing: ReevuMessageState[],
  page: { messages: ReevuBackendMessage[] },
): ReevuMessageState[] {
  const existingIds = new Set(existing.map(message => message.id))
  const appended = page.messages
    .filter(message => !existingIds.has(message.id))
    .map(toReevuMessageState)

  return [...existing, ...appended]
}

export function hasMoreReevuMessages(page: { nextCursor: string | null }): boolean {
  return page.nextCursor !== null
}
