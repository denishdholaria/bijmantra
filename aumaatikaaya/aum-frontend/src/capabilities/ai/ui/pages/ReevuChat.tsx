/**
 * ReevuChat — Full-page REEVU Chat
 */

import * as React from 'react'
import { useNavigate } from 'react-router-dom'
import { toast } from 'sonner'
import {
	AssistantRuntimeProvider, SelectionToolbarPrimitive, ThreadListPrimitive, ThreadPrimitive,
	useAui, useAuiState, useExternalStoreRuntime,
} from '@assistant-ui/react'
import type { AppendMessage, ExternalStoreThreadListAdapter, ThreadMessageLike } from '@assistant-ui/react'
import { ReevuLogo } from '@/components/ai/ReevuTrigger'
import {
	Archive, ArchiveRestore, ArrowDown, ArrowDownLeft, ArrowUpRight, ClipboardCheck, Download, Ellipsis,
	FileText, GitCompareArrows, PanelLeft, PanelsTopLeft, Paperclip, Pencil, Plus, Quote, RotateCcw, Settings, ShieldCheck, Sprout, Trash2, X,
} from 'lucide-react'
import { Button } from '@/shared/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/shared/ui/dialog'
import {
	DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger,
} from '@/shared/ui/dropdown-menu'
import { cn } from '@/shared/lib/utils'
import { isReevuGreeting, useReevuChat, type ReevuMessage } from '@/platform/ai-runtime/useReevuChat'
import { downloadReevuExport } from '@/platform/ai-runtime/reevu-export'
import { ReevuModelPicker } from '@/platform/ai-runtime/ReevuModelPicker'
import { reusableMessages } from '@/platform/ai-runtime/reevuThreadStore'
import { contextScopeLabel } from '@/platform/ai-runtime/reevu-chat-stream'
import { ProposalReviewModal } from '@/components/ai/ProposalReviewModal'
import { ReevuComposer } from '@/components/ai/ReevuComposer'
import { ReevuMessageBubble } from '@/components/ai/ReevuMessageBubble'
import ReevuWorkbenchPanel from '@/components/ai/ReevuWorkbenchPanel'
import {
	ReevuApprovalTray,
	ReevuArtifactDrawer,
} from '@/components/ai/ReevuWorkbenchOverlays'
import { useAuthStore } from '@/platform/auth/auth'
import {
	applyReevuApprovalGateServerState,
	buildReevuWorkbenchState,
	persistReevuAdvisoryCaseFile,
	type ReevuApprovalGate,
	type ReevuApprovalGateServerState,
	type ReevuArtifact,
	type ReevuPlaybook,
	type ReevuToolDefinition,
} from '@/lib/reevu-workbench'
import {
	ingestReevuArtifact,
	listReevuConnectors,
	listReevuPlaybooks,
	recordReevuApprovalDecision,
	recordReevuApprovalExecution,
	syncReevuWorkbenchProjection,
	type ReevuApprovalDecisionAction,
} from '@/lib/reevu-workbench-api'

const STARTER_PROMPTS = [
	{ icon: Sprout, label: 'Plan a field trial', prompt: 'Help me plan a field trial. What details do you need to recommend a design?' },
	{ icon: GitCompareArrows, label: 'Compare varieties', prompt: 'Help me compare varieties using the trial results I provide. Which traits and sources of uncertainty should I consider?' },
	{ icon: ClipboardCheck, label: 'Review a protocol', prompt: 'Help me review a research protocol. Ask for the protocol and flag gaps that could affect reproducibility.' },
]

const MAX_QUOTE_LENGTH = 600
const MAX_ADVISORY_MESSAGE_LENGTH = 4000

function toThreadMessage(message: ReevuMessage): ThreadMessageLike {
	return { id: message.id, role: message.role, createdAt: message.timestamp, content: message.content }
}

export function ReevuChat() {
	const chat = useReevuChat({ autoScroll: false })
	const conversation = React.useMemo(() => chat.messages.filter(message => !isReevuGreeting(message)), [chat.messages])
	const { sendMessage } = chat
	const onNew = React.useCallback((message: AppendMessage) => {
		const text = message.content.map(part => part.type === 'text' ? part.text : '').join('')
		return sendMessage(text)
	}, [sendMessage])
	const {
		threads: regularThreads,
		archivedThreads: archivedThreadList,
		activeThreadId: currentThreadId,
		switchReevuThread,
		createReevuThread,
		renameReevuThread,
		archiveReevuThread,
		unarchiveReevuThread,
		deleteReevuThread,
	} = chat
	const threadListAdapter = React.useMemo<ExternalStoreThreadListAdapter>(() => {
		return {
			// Deprecated field, still the supported way to seed the runtime's
			// main thread from an external store in 0.15.x.
			threadId: currentThreadId ?? undefined,
			threads: [...regularThreads]
				.sort((a, b) => b.updatedAt - a.updatedAt)
				.map((thread) => ({
					id: thread.id,
					remoteId: thread.id,
					status: 'regular' as const,
					title: thread.title,
				})),
			archivedThreads: [...archivedThreadList]
				.sort((a, b) => b.updatedAt - a.updatedAt)
				.map((thread) => ({
					id: thread.id,
					remoteId: thread.id,
					status: 'archived' as const,
					title: thread.title,
				})),
			onSwitchToThread: (threadId) => switchReevuThread(threadId),
			onSwitchToNewThread: () => { createReevuThread() },
			onRename: (threadId, title) => renameReevuThread(threadId, title),
			onArchive: (threadId) => archiveReevuThread(threadId),
			onUnarchive: (threadId) => unarchiveReevuThread(threadId),
			onDelete: (threadId) => deleteReevuThread(threadId),
		}
	}, [regularThreads, archivedThreadList, currentThreadId, switchReevuThread, createReevuThread, renameReevuThread, archiveReevuThread, unarchiveReevuThread, deleteReevuThread])
	const runtime = useExternalStoreRuntime({
		messages: conversation,
		convertMessage: toThreadMessage,
		isRunning: chat.isProcessing,
		onNew,
		adapters: { threadList: threadListAdapter },
	})

	return (
		<AssistantRuntimeProvider runtime={runtime}>
			<ReevuChatScreen chat={chat} conversation={conversation} />
		</AssistantRuntimeProvider>
	)
}

function ReevuChatScreen({ chat, conversation }: {
	chat: ReturnType<typeof useReevuChat>
	conversation: ReevuMessage[]
}) {
	const navigate = useNavigate()
	const token = useAuthStore((state) => state.token)
	// /ai-settings is superuser-gated; non-superusers get Access Denied there,
	// so settings entry points must not lead them into that dead end now that
	// the in-chat model picker covers their needs.
	const isSuperuser = useAuthStore((state) => state.user?.is_superuser ?? false)

	const {
		messages,
		input,
		setInput,
		isProcessing,
		agentMode,
		setAgentMode,
		pendingAttachments,
		effectiveBackend,
		backendStatus,
		isCheckingStatus,
		refreshStatus,
		selectedProvider,
		selectedModel,
		setModelSelection,
		sendMessage,
		retryFailedTurn,
		retryMessageId,
		stopResponse,
		toolControls,
		clearHistory,
		addAttachments,
		removeAttachment,
		voice
	} = chat
	const aui = useAui()
	const draftQuote = useAuiState(state => state.thread.composer.quote)

	const [reviewProposalId, setReviewProposalId] = React.useState<number | null>(null)
	const [serverApprovalGates, setServerApprovalGates] = React.useState<ReevuApprovalGateServerState[]>([])
	const [serverToolRegistry, setServerToolRegistry] = React.useState<ReevuToolDefinition[]>([])
	const [serverPlaybooks, setServerPlaybooks] = React.useState<ReevuPlaybook[]>([])
	const [dialog, setDialog] = React.useState<'details' | 'workbench' | 'clear' | null>(null)
	const [isArtifactDrawerOpen, setIsArtifactDrawerOpen] = React.useState(false)
	const [isApprovalTrayOpen, setIsApprovalTrayOpen] = React.useState(false)
	const [busyWorkbenchAction, setBusyWorkbenchAction] = React.useState<string | null>(null)
	const [showThreadListMobile, setShowThreadListMobile] = React.useState(false)
	const previousActiveThreadIdRef = React.useRef(chat.activeThreadId)
	React.useEffect(() => {
		if (previousActiveThreadIdRef.current !== chat.activeThreadId) {
			previousActiveThreadIdRef.current = chat.activeThreadId
			aui.thread.composer().setQuote(undefined)
			setShowThreadListMobile(false)
		}
	}, [aui, chat.activeThreadId])
	const inputRef = React.useRef<HTMLTextAreaElement>(null)
	const menuRef = React.useRef<HTMLButtonElement>(null)
	const sharedMessages = React.useMemo(() => reusableMessages(messages), [messages])
	const workbenchState = React.useMemo(() => buildReevuWorkbenchState(sharedMessages), [sharedMessages])
	const syncedWorkbenchState = React.useMemo(
		() => applyReevuApprovalGateServerState(workbenchState, serverApprovalGates),
		[serverApprovalGates, workbenchState],
	)
	const displayWorkbenchState = React.useMemo(() => ({
		...syncedWorkbenchState,
		toolRegistry: backendStatus.agentRuntime ? toolControls.specs.map(spec => ({
			id: spec.name,
			displayName: spec.name.replace(/_/g, ' '),
			description: spec.description,
			category: 'workspace' as const,
			authorityLevel: 'read_only',
			trustState: 'partial' as const,
			permissions: [],
			auditEvent: 'tool_result',
		})) : serverToolRegistry.length > 0 ? serverToolRegistry : syncedWorkbenchState.toolRegistry,
		playbooks: backendStatus.agentRuntime ? [] : serverPlaybooks.length > 0 ? serverPlaybooks : syncedWorkbenchState.playbooks,
	}), [backendStatus.agentRuntime, serverPlaybooks, serverToolRegistry, syncedWorkbenchState, toolControls])
	const pendingApprovalCount = syncedWorkbenchState.approvalGates.filter(gate => (
		!['approved', 'rejected', 'reviewed', 'cancelled'].includes(gate.status)
	)).length

	React.useEffect(() => {
		if (!token || isCheckingStatus || !backendStatus.reachable || backendStatus.agentRuntime) return
		let cancelled = false
		void Promise.all([
			listReevuConnectors({ token }),
			listReevuPlaybooks({ token }),
		])
			.then(([connectors, playbooks]) => {
				if (cancelled) return
				setServerToolRegistry(connectors.map(connector => ({
					id: connector.connector_id,
					displayName: connector.display_name,
					category: connector.category as ReevuToolDefinition['category'],
					description: connector.description,
					authorityLevel: connector.authority_level,
					trustState: connector.trust_state as ReevuToolDefinition['trustState'],
					permissions: connector.permissions,
					auditEvent: connector.audit_event,
				})))
				setServerPlaybooks(playbooks.map(playbook => ({
					id: playbook.id,
					title: playbook.title,
					description: playbook.description,
					lanes: playbook.lanes,
					triggerHint: playbook.trigger_hint,
					trustState: playbook.trust_state as ReevuPlaybook['trustState'],
				})))
			})
			.catch(() => {
				// Keep frontend fallback registry available if the backend registry is temporarily unreachable.
			})
		return () => {
			cancelled = true
		}
	}, [token, isCheckingStatus, backendStatus.reachable, backendStatus.agentRuntime])

	React.useEffect(() => {
		if (isCheckingStatus || !backendStatus.reachable || backendStatus.agentRuntime) return
		try {
			persistReevuAdvisoryCaseFile(workbenchState.caseFile)
		} catch {
			// Local persistence is a convenience layer; REEVU should keep running if storage is unavailable.
		}
		if (!token || !workbenchState.caseFile) {
			return
		}

		const controller = new AbortController()
		void syncReevuWorkbenchProjection({
			state: workbenchState,
			messages: sharedMessages,
			token,
			signal: controller.signal,
		})
			.then((response) => {
				if (!response) return
				setServerApprovalGates(response.approval_gates.map(gate => ({
					approval_id: gate.approval_id,
					status: gate.status,
					decided_at: gate.decided_at,
					decision_rationale: gate.decision_rationale,
				})))
			})
			.catch(() => {
				// Backend sync is authoritative when available; local storage remains the offline fallback.
			})

		return () => controller.abort()
	}, [sharedMessages, token, workbenchState, isCheckingStatus, backendStatus.reachable, backendStatus.agentRuntime])

	const handleApprovalDecision = React.useCallback(async (
		gate: ReevuApprovalGate,
		action: ReevuApprovalDecisionAction,
	) => {
		if (!token) {
			throw new Error('Authentication is required to record a REEVU approval decision.')
		}

		const response = await recordReevuApprovalDecision({
			approvalId: gate.id,
			action,
			rationale: `${action.replace('_', ' ')} from REEVU workbench panel.`,
			token,
		})
		setServerApprovalGates(previous => {
			const next = previous.filter(entry => entry.approval_id !== response.approval_id)
			return [
				...next,
				{
					approval_id: response.approval_id,
					status: response.status,
					decided_at: response.decided_at,
					decision_rationale: response.decision_rationale,
				},
			]
		})
	}, [token])

	const handleArtifactIngest = React.useCallback(async (artifact: ReevuArtifact) => {
		if (!token || !syncedWorkbenchState.caseFile) {
			toast.error('Start or sync a REEVU case before ingesting artifacts.')
			return
		}

		setBusyWorkbenchAction(`artifact:${artifact.id}`)
		try {
			await ingestReevuArtifact({
				token,
				caseId: syncedWorkbenchState.caseFile.id,
				artifact: {
					artifact_id: artifact.id,
					kind: artifact.kind,
					file_name: artifact.title,
					source: artifact.source,
					metadata: {
						detail: artifact.detail,
						original_trust_state: artifact.trustState,
						ui_source: 'reevu_chat_artifact_drawer',
					},
				},
			})
			toast.success('Artifact profiled as task context')
		} catch (error) {
			toast.error(error instanceof Error ? error.message : 'Artifact ingestion failed')
		} finally {
			setBusyWorkbenchAction(null)
		}
	}, [syncedWorkbenchState.caseFile, token])

	const handleApprovalExecution = React.useCallback(async (gate: ReevuApprovalGate) => {
		if (!token) {
			toast.error('Authentication is required to queue a REEVU execution receipt.')
			return
		}

		setBusyWorkbenchAction(`execution:${gate.id}`)
		try {
			const receipt = await recordReevuApprovalExecution({
				approvalId: gate.id,
				token,
				action: 'execute',
				idempotencyKey: `${gate.id}:execute:${gate.status}`,
				rollbackStrategy: 'No direct mutation is performed by the REEVU workbench; downstream domain executor must attach rollback receipt.',
				payload: {
					tool_name: gate.toolName,
					tool_display_name: gate.toolDisplayName,
					records_touched: gate.recordsTouched,
				},
			})
			toast.success(receipt.execution_status === 'queued'
				? 'Execution receipt queued after approval'
				: 'Execution blocked until approval is complete')
		} catch (error) {
			toast.error(error instanceof Error ? error.message : 'Execution receipt failed')
		} finally {
			setBusyWorkbenchAction(null)
		}
	}, [token])

	const caseId = displayWorkbenchState.caseFile?.id
	const scopeNote = contextScopeLabel(messages.length)
	const statusLabel = isProcessing ? 'Responding…' : isCheckingStatus ? 'Connecting…' : effectiveBackend.ready ? 'Ready' : 'Unavailable'

	const quoteText = draftQuote ? Array.from(draftQuote.text).slice(0, MAX_QUOTE_LENGTH).join('') : ''
	const handleSend = () => {
		if (!draftQuote) return sendMessage()
		const request = `Quoted from an earlier REEVU reply:\n${quoteText.replace(/^/gm, '> ')}\n\n${input.trim() || 'Review the attached context in light of this quote.'}`
		if (Array.from(request).length > MAX_ADVISORY_MESSAGE_LENGTH) {
			toast.error('Shorten your message to fit with the quote, or remove the quote.')
			return
		}
		return sendMessage(request, () => {
			const composer = aui.thread.composer()
			if (composer.getState().quote === draftQuote) composer.setQuote(undefined)
		})
	}

	return (
		<ThreadPrimitive.Root className="flex h-full min-h-0 overflow-hidden bg-[hsl(var(--app-shell-panel))] text-[hsl(var(--foreground))] [container-type:size]">
			<ReevuThreadList chat={chat} />
			{showThreadListMobile && (
				<div className="fixed inset-0 z-40 md:hidden">
					<button
						type="button"
						aria-label="Close conversations"
						className="absolute inset-0 bg-black/30"
						onClick={() => setShowThreadListMobile(false)}
					/>
					<div className="absolute inset-y-0 left-0 shadow-xl">
						<ReevuThreadList chat={chat} className="flex h-full w-72" />
					</div>
				</div>
			)}
			<div className="flex min-w-0 flex-1 flex-col">
			<header className="shrink-0 border-b border-[hsl(var(--border))] bg-[hsl(var(--card))]">
				<div className="mx-auto flex max-w-5xl items-center justify-between gap-3 px-3 py-1.5 sm:px-7 sm:py-2">
					<div className="flex min-w-0 items-center gap-2.5">
						<button
							type="button"
							aria-label="Conversations"
							aria-expanded={showThreadListMobile}
							className="flex size-11 shrink-0 items-center justify-center rounded-xl border border-[hsl(var(--border))] text-[hsl(var(--foreground))] hover:bg-[hsl(var(--accent))] md:hidden"
							onClick={() => setShowThreadListMobile((open) => !open)}
						>
							<PanelLeft className="size-5" />
						</button>
						<ReevuLogo className="size-8 shrink-0" />
						<div className="min-w-0">
							<h1 className="text-sm font-bold tracking-wide">REEVU</h1>
							<p role="status" className="flex items-center gap-1.5 text-xs text-[hsl(var(--muted-foreground))]">
								<span aria-hidden="true" className={cn(
									'size-1.5 rounded-full',
									isProcessing || isCheckingStatus ? 'animate-pulse bg-amber-500' :
										effectiveBackend.ready ? 'bg-emerald-500' : 'bg-slate-400',
								)} />
								{statusLabel}
							</p>
						</div>
					</div>
					<DropdownMenu modal={false}>
						<DropdownMenuTrigger asChild>
							<button
								ref={menuRef}
								type="button"
								aria-label="Chat options"
								className="flex h-11 min-w-11 items-center justify-center gap-1.5 rounded-xl border border-[hsl(var(--border))] px-2.5 text-sm font-medium text-[hsl(var(--foreground))] hover:bg-[hsl(var(--accent))] sm:px-3"
							>
								<span className="hidden sm:inline">Options</span>
								<Ellipsis className="size-5" />
								{pendingApprovalCount > 0 && (
									<span className="rounded-full bg-amber-100 px-1.5 text-xs text-amber-900 dark:bg-amber-950 dark:text-amber-300">
										{pendingApprovalCount}<span className="sr-only"> pending approvals</span>
									</span>
								)}
							</button>
						</DropdownMenuTrigger>
						<DropdownMenuContent align="end" collisionPadding={12} className="w-56 rounded-xl p-1.5 [&_[role=menuitem]]:min-h-11">
							<DropdownMenuItem onSelect={() => setDialog('details')}><Settings /> Model and status</DropdownMenuItem>
							<DropdownMenuItem onSelect={() => navigate('/reevu/cases')}><Archive /> Case files</DropdownMenuItem>
							{caseId && (
								<DropdownMenuItem onSelect={() => navigate(`/reevu/cases/${encodeURIComponent(caseId)}`)}>
									<FileText /> Current case
								</DropdownMenuItem>
							)}
							<DropdownMenuItem onSelect={() => setDialog('workbench')}><PanelsTopLeft /> Workbench</DropdownMenuItem>
							{displayWorkbenchState.artifacts.length > 0 && (
								<DropdownMenuItem onSelect={() => setIsArtifactDrawerOpen(true)}><Paperclip /> Artifacts</DropdownMenuItem>
							)}
							{displayWorkbenchState.approvalGates.length > 0 && (
								<DropdownMenuItem onSelect={() => setIsApprovalTrayOpen(true)}><ShieldCheck /> Approvals</DropdownMenuItem>
							)}
							{isSuperuser && (
								<DropdownMenuItem onSelect={() => navigate('/ai-settings')}><Settings /> AI settings</DropdownMenuItem>
							)}
							<DropdownMenuSeparator />
							<DropdownMenuItem
								disabled={conversation.length === 0 || isProcessing}
								onSelect={() => {
									if (!downloadReevuExport(conversation)) toast.info('Nothing to export yet')
								}}
							>
								<Download /> Export chat
							</DropdownMenuItem>
							<DropdownMenuItem disabled={conversation.length === 0 || isProcessing} onSelect={() => setDialog('clear')}>
								<Trash2 /> Clear chat
							</DropdownMenuItem>
						</DropdownMenuContent>
					</DropdownMenu>
				</div>
			</header>

			<ThreadPrimitive.Viewport asChild>
				<section aria-label="Conversation" className="min-h-0 min-w-0 flex-1 overflow-y-auto overscroll-contain">
					{conversation.length === 0 ? (
						<div className="mx-auto flex min-h-full w-full max-w-3xl flex-col items-center justify-center px-4 py-6 text-center sm:px-7 sm:py-12">
							<div className="mb-4 grid size-14 place-items-center rounded-2xl border border-[hsl(var(--border))] bg-[hsl(var(--accent))] shadow-sm sm:mb-5 sm:size-16">
								<ReevuLogo className="size-9 sm:size-10" />
							</div>
							<h2 className="text-[1.7rem] font-semibold leading-tight tracking-tight sm:text-4xl">What are you working on?</h2>
							<p className="mt-2 max-w-md text-sm leading-6 text-[hsl(var(--muted-foreground))] sm:text-base">
								Ask about plant breeding, field trials, or research methods.
							</p>
							<div className="mt-5 grid w-full max-w-sm gap-2 text-left sm:mt-7 sm:max-w-none sm:grid-cols-3">
								{STARTER_PROMPTS.map(({ icon: Icon, label, prompt }) => (
									<button
										key={label}
										type="button"
										className="group flex min-h-12 items-center gap-2.5 rounded-xl border border-[hsl(var(--border))] bg-[hsl(var(--card))] px-3 py-2 text-left text-sm font-medium text-[hsl(var(--foreground))] shadow-sm transition-colors hover:bg-[hsl(var(--accent))] sm:min-h-16"
										onClick={() => {
											if (input.trim()) {
												setInput(`${input.trimEnd()}

	${prompt}`)
											} else {
												setInput(prompt)
											}
											inputRef.current?.focus({ preventScroll: true })
										}}
									>
										<Icon className="size-4 shrink-0 text-[hsl(var(--primary-text))]" />
										<span className="flex-1">{label}</span>
										<ArrowDownLeft aria-hidden="true" className="size-4 shrink-0 text-[hsl(var(--muted-foreground))] group-hover:text-[hsl(var(--primary-text))]" />
									</button>
								))}
							</div>
						</div>
					) : (
						<div className="mx-auto w-full max-w-3xl space-y-5 px-4 py-5 sm:space-y-7 sm:px-7 sm:py-8">
							{conversation.map((message, position) => {
								const isStreaming = isProcessing && position === conversation.length - 1 && message.role === 'assistant'
								if (isStreaming && !message.content && !message.metadata?.tool_results) return null
								const canQuote = message.role === 'assistant' && message.content.trim() && !isStreaming &&
									!message.metadata?.request_only && message.id !== retryMessageId && message.metadata?.provider !== 'System' && !message.metadata?.safe_failure
								return (
									<div key={message.id}>
										<ReevuMessageBubble
											message={message}
											onReview={setReviewProposalId}
											onQuote={canQuote ? () => {
												aui.thread.composer().setQuote({ messageId: message.id, text: message.content })
												inputRef.current?.focus({ preventScroll: true })
											} : undefined}
											showMissingTrace={!backendStatus.advisoryOnly && !backendStatus.agentRuntime}
											showProvenance={position === conversation.length - 1 && !isStreaming}
											isStreaming={isStreaming}
										/>
										{message.id === retryMessageId && (
											<Button
												variant="outline"
												className="ml-9 mt-2 h-11 gap-2 rounded-xl sm:ml-10"
												onClick={() => void retryFailedTurn()}
												disabled={isProcessing}
											>
												<RotateCcw className="size-4" /> Retry reply
											</Button>
										)}
									</div>
								)
							})}
							{isProcessing && (
								<Button variant="outline" size="sm" onClick={stopResponse}>
									Stop response
								</Button>
							)}
						</div>
					)}
					{conversation.length > 0 && (
						<div className="pointer-events-none sticky bottom-2 z-10 h-0">
							<ThreadPrimitive.ScrollToBottom
								behavior="auto"
								className="pointer-events-auto absolute bottom-0 left-1/2 flex h-11 -translate-x-1/2 items-center gap-2 whitespace-nowrap rounded-full border border-[hsl(var(--border))] bg-[hsl(var(--card))] px-3 text-sm font-medium text-[hsl(var(--foreground))] shadow-sm hover:bg-[hsl(var(--accent))] disabled:invisible"
							>
								<ArrowDown className="size-4" /> Jump to latest
							</ThreadPrimitive.ScrollToBottom>
						</div>
					)}
				</section>
			</ThreadPrimitive.Viewport>

			<SelectionToolbarPrimitive.Root className="z-50">
				<SelectionToolbarPrimitive.Quote
					className="flex min-h-11 items-center gap-2 rounded-xl bg-[hsl(var(--primary))] px-3 text-sm font-semibold text-[hsl(var(--primary-foreground))] shadow-lg hover:bg-[hsl(var(--primary)/0.9)]"
					onClick={() => inputRef.current?.focus({ preventScroll: true })}
				>
					<Quote className="size-4" /> Quote selection
				</SelectionToolbarPrimitive.Quote>
			</SelectionToolbarPrimitive.Root>

			<footer className="shrink-0 border-t border-[hsl(var(--border))] bg-[hsl(var(--app-shell-panel))] pt-2.5 pb-[max(0.625rem,env(safe-area-inset-bottom))] sm:pt-3 sm:pb-4 [@container_(max-height:360px)]:pt-1 [@container_(max-height:360px)]:pb-1">
				<div className="mx-auto w-full max-w-3xl px-3 sm:px-7">
					{!isCheckingStatus && !effectiveBackend.ready && (
						<button
							type="button"
							onClick={() => setDialog('details')}
							className="mb-2 flex min-h-11 w-full items-center justify-between gap-2 rounded-xl bg-amber-50 px-3 text-left text-sm text-amber-900 hover:bg-amber-100 dark:bg-amber-950/50 dark:text-amber-100"
						>
							<span>REEVU is unavailable</span>
							<span className="inline-flex items-center gap-1 font-medium">Details <ArrowUpRight className="size-4" /></span>
						</button>
					)}
					<div className={cn(
						'grid min-w-0 gap-2',
						draftQuote && '[@container_(min-width:560px)_and_(max-height:420px)]:grid-cols-[11rem_minmax(0,1fr)]',
					)}>
						{draftQuote && (
							<div className="flex min-w-0 self-start items-center gap-2 rounded-xl border border-[hsl(var(--border))] bg-[hsl(var(--card))] py-1 pl-3 pr-1">
								<Quote aria-hidden="true" className="size-4 shrink-0 text-[hsl(var(--primary-text))]" />
								<blockquote className="line-clamp-2 min-w-0 flex-1 text-xs text-[hsl(var(--muted-foreground))] [overflow-wrap:anywhere]">
									{quoteText}{quoteText.length < draftQuote.text.length ? '…' : ''}
								</blockquote>
								<button
									type="button"
									className="grid size-11 shrink-0 place-items-center rounded-lg text-[hsl(var(--muted-foreground))] hover:bg-[hsl(var(--accent))]"
									aria-label="Remove quote"
									onClick={() => {
										aui.thread.composer().setQuote(undefined)
										inputRef.current?.focus({ preventScroll: true })
									}}
								>
									<X className="size-4" />
								</button>
							</div>
						)}
						<ReevuComposer
							toolControls={toolControls}
							ref={inputRef}
							input={input}
							setInput={setInput}
							isProcessing={isProcessing}
							onSend={handleSend}
							voice={voice}
							agentMode={agentMode}
							onAgentModeChange={setAgentMode}
							attachments={pendingAttachments}
							onAttachFiles={addAttachments}
							onRemoveAttachment={removeAttachment}
						/>
					</div>
					{backendStatus.advisoryOnly && (
						<p className="mt-1.5 text-center text-xs text-[hsl(var(--muted-foreground))] [@container_(max-height:360px)]:sr-only">
							Advisory only. Uses the context you share.
						</p>
					)}
				</div>
			</footer>
			</div>

			<Dialog open={dialog !== null} onOpenChange={open => { if (!open) setDialog(null) }}>
				<DialogContent
					className={cn(
						'max-h-[85dvh] w-[calc(100%-1.5rem)] overflow-y-auto rounded-xl p-4 sm:p-6',
						dialog === 'workbench' && 'max-w-2xl',
					)}
					onCloseAutoFocus={(event) => {
						event.preventDefault()
						menuRef.current?.focus()
					}}
				>
					<DialogHeader className="pr-6 text-left">
						<DialogTitle>{dialog === 'workbench' ? 'Workbench' : dialog === 'clear' ? 'Clear chat?' : 'Model and status'}</DialogTitle>
						<DialogDescription>
							{dialog === 'workbench' ? 'Review tools and activity for the current conversation.' :
								dialog === 'clear' ? 'This removes the conversation stored in this browser.' :
									isCheckingStatus ? 'Checking the connection to REEVU.' : effectiveBackend.name}
						</DialogDescription>
					</DialogHeader>
					{dialog === 'workbench' && (
						<ReevuWorkbenchPanel state={displayWorkbenchState} onApprovalDecision={handleApprovalDecision} />
					)}
					{dialog === 'details' && (
						<div className="min-w-0 space-y-3">
							{backendStatus.codex && (
								<p className="text-sm">Agent model · {backendStatus.codexModel ?? 'Server default'}{backendStatus.codexProvider && ` · ${backendStatus.codexProvider}`}</p>
							)}
							{backendStatus.agentRuntime && <p className="text-sm">Advisory chat model</p>}
							<ReevuModelPicker
								owner={chat.modelOwner}
								status={backendStatus}
								selection={{ provider: selectedProvider, model: selectedModel }}
								onSelect={({ provider, model }) => setModelSelection(provider, model)}
								isProcessing={isProcessing}
								className="h-11 max-w-full rounded-xl text-sm"
							/>
							{scopeNote && <p className="text-sm text-[hsl(var(--muted-foreground))]">{scopeNote}.</p>}
							{!effectiveBackend.ready && !isCheckingStatus && (
								<Button type="button" variant="outline" size="sm" onClick={() => void refreshStatus(true)}>Check again</Button>
							)}
						</div>
					)}
					{dialog === 'clear' && (
						<DialogFooter className="gap-2">
							<Button type="button" variant="outline" onClick={() => setDialog(null)}>Cancel</Button>
							<Button type="button" variant="destructive" onClick={() => {
								clearHistory()
								aui.thread.composer().setQuote(undefined)
								setDialog(null)
							}}>Clear chat</Button>
						</DialogFooter>
					)}
				</DialogContent>
			</Dialog>

			<ReevuArtifactDrawer
				isOpen={isArtifactDrawerOpen}
				artifacts={displayWorkbenchState.artifacts}
				busyKey={busyWorkbenchAction}
				onClose={() => setIsArtifactDrawerOpen(false)}
				onIngest={handleArtifactIngest}
				onOpenCases={() => navigate('/reevu/cases')}
			/>

			<ReevuApprovalTray
				isOpen={isApprovalTrayOpen}
				gates={displayWorkbenchState.approvalGates}
				busyKey={busyWorkbenchAction}
				onClose={() => setIsApprovalTrayOpen(false)}
				onDecision={handleApprovalDecision}
				onExecution={handleApprovalExecution}
			/>

			<ProposalReviewModal
				proposalId={reviewProposalId!}
				isOpen={!!reviewProposalId}
				onClose={() => setReviewProposalId(null)}
				onActionComplete={() => setReviewProposalId(null)}
			/>
		</ThreadPrimitive.Root>
	)
}

function ReevuThreadList({ chat, className }: { chat: ReturnType<typeof useReevuChat>; className?: string }) {
	return (
		<ThreadListPrimitive.Root
			className={cn(
				'hidden w-72 shrink-0 flex-col border-r border-[hsl(var(--border))] bg-[hsl(var(--app-shell-panel))] md:flex',
				className,
			)}
		>
			<div className="flex items-center justify-between px-3 pb-2 pt-3">
				<h2 className="text-xs font-semibold uppercase tracking-[0.2em] text-[hsl(var(--muted-foreground))]">
					Conversations
				</h2>
				<ThreadListPrimitive.New asChild>
					<button
						type="button"
						aria-label="New conversation"
						className="flex size-9 items-center justify-center rounded-lg text-[hsl(var(--muted-foreground))] transition-colors hover:bg-[hsl(var(--accent))] hover:text-[hsl(var(--foreground))]"
					>
						<Plus className="size-4" />
					</button>
				</ThreadListPrimitive.New>
			</div>
			<nav aria-label="Conversations" className="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
				<ThreadListPrimitive.Items>
					{() => <ReevuThreadListItem />}
				</ThreadListPrimitive.Items>
				{chat.archivedThreads.length > 0 && (
					<>
						<h3 className="px-2 pb-1 pt-3 text-[10px] font-semibold uppercase tracking-[0.2em] text-[hsl(var(--muted-foreground))]">
							Archived
						</h3>
						<ThreadListPrimitive.Items archived>
							{() => <ReevuThreadListItem />}
						</ThreadListPrimitive.Items>
					</>
				)}
			</nav>
		</ThreadListPrimitive.Root>
	)
}

function ReevuThreadListItem() {
	const aui = useAui()
	const item = useAuiState((state) => state.threadListItem)
	const mainThreadId = useAuiState((state) => state.threads.mainThreadId)
	const [isRenaming, setIsRenaming] = React.useState(false)
	const [draftTitle, setDraftTitle] = React.useState('')
	const [confirmingDelete, setConfirmingDelete] = React.useState(false)
	const isActive = item.id === mainThreadId
	const isArchived = item.status === 'archived'
	const title = item.title?.trim() || 'New conversation'

	const saveRename = (event: React.FormEvent) => {
		event.preventDefault()
		const nextTitle = draftTitle.trim()
		if (nextTitle) aui.threadListItem().rename(nextTitle)
		setIsRenaming(false)
	}

	if (isRenaming) {
		return (
			<form onSubmit={saveRename} className="mb-1 flex items-center gap-1 rounded-lg bg-[hsl(var(--accent)/0.5)] px-2 py-1.5">
				<input
					ref={(element) => element?.focus()}
					value={draftTitle}
					onChange={(event) => setDraftTitle(event.target.value)}
					onKeyDown={(event) => {
						if (event.key === 'Escape') setIsRenaming(false)
					}}
					aria-label="Conversation title"
					className="min-w-0 flex-1 rounded-md border border-[hsl(var(--border))] bg-[hsl(var(--background))] px-2 py-1 text-sm text-[hsl(var(--foreground))] outline-none focus:ring-2 focus:ring-[hsl(var(--ring))]"
				/>
				<button
					type="submit"
					className="shrink-0 rounded-md px-2 py-1 text-xs font-medium text-[hsl(var(--primary-text))] hover:bg-[hsl(var(--accent))]"
				>
					Save
				</button>
			</form>
		)
	}

	return (
		<div
			className={cn(
				'group mb-1 flex items-center gap-1 rounded-lg px-1 py-1 transition-colors',
				isActive && !isArchived
					? 'bg-[hsl(var(--accent)/0.5)]'
					: 'hover:bg-[hsl(var(--accent)/0.5)]',
			)}
		>
			<button
				type="button"
				onClick={() => aui.threadListItem().switchTo()}
				aria-current={isActive ? 'true' : undefined}
				className="min-w-0 flex-1 rounded-md px-2 py-1.5 text-left"
			>
				<span
					className={cn(
						'block truncate text-sm',
						isActive && !isArchived
							? 'font-medium text-[hsl(var(--primary-text))]'
							: 'text-[hsl(var(--foreground))]',
					)}
				>
					{title}
				</span>
				{item.lastMessageAt && (
					<span className="block text-[11px] text-[hsl(var(--muted-foreground))]">
						{new Date(item.lastMessageAt).toLocaleString(undefined, {
							month: 'short',
							day: 'numeric',
							hour: 'numeric',
							minute: '2-digit',
						})}
					</span>
				)}
			</button>
			{!isArchived && (
				<button
					type="button"
					aria-label={`Rename ${title}`}
					className="shrink-0 rounded-md p-1.5 text-[hsl(var(--muted-foreground))] opacity-0 transition-opacity hover:bg-[hsl(var(--accent))] hover:text-[hsl(var(--foreground))] focus-visible:opacity-100 group-hover:opacity-100"
					onClick={() => {
						setDraftTitle(title)
						setIsRenaming(true)
					}}
				>
					<Pencil className="size-3.5" />
				</button>
			)}
			{isArchived ? (
				<button
					type="button"
					aria-label={`Unarchive ${title}`}
					className="shrink-0 rounded-md p-1.5 text-[hsl(var(--muted-foreground))] opacity-0 transition-opacity hover:bg-[hsl(var(--accent))] hover:text-[hsl(var(--foreground))] focus-visible:opacity-100 group-hover:opacity-100"
					onClick={() => aui.threadListItem().unarchive()}
				>
					<ArchiveRestore className="size-3.5" />
				</button>
			) : (
				<button
					type="button"
					aria-label={`Archive ${title}`}
					className="shrink-0 rounded-md p-1.5 text-[hsl(var(--muted-foreground))] opacity-0 transition-opacity hover:bg-[hsl(var(--accent))] hover:text-[hsl(var(--foreground))] focus-visible:opacity-100 group-hover:opacity-100"
					onClick={() => aui.threadListItem().archive()}
				>
					<Archive className="size-3.5" />
				</button>
			)}
			{confirmingDelete ? (
				<button
					type="button"
					aria-label={`Confirm delete ${title}`}
					className="shrink-0 rounded-md px-1.5 py-1 text-[11px] font-medium text-[hsl(var(--destructive))] hover:bg-[hsl(var(--destructive)/0.1)]"
					onClick={() => aui.threadListItem().delete()}
				>
					Delete?
				</button>
			) : (
				<button
					type="button"
					aria-label={`Delete ${title}`}
					className="shrink-0 rounded-md p-1.5 text-[hsl(var(--muted-foreground))] opacity-0 transition-opacity hover:bg-[hsl(var(--destructive)/0.1)] hover:text-[hsl(var(--destructive))] focus-visible:opacity-100 group-hover:opacity-100"
					onClick={() => setConfirmingDelete(true)}
				>
					<Trash2 className="size-3.5" />
				</button>
			)}
		</div>
	)
}

export default ReevuChat
