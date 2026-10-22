/**
 * ReevuChat — Full-page REEVU Chat
 */

import { useRef } from 'react'
import * as React from 'react'
import { useNavigate } from 'react-router-dom'
import { toast } from 'sonner'
import { ReevuLogo } from '@/components/ai/ReevuTrigger'
import { ArrowLeft, Trash2, Settings, KeyRound, FlaskConical, Dna, BarChart3, TrendingUp, Wheat, Microscope, Info, Archive, Command, PanelRightOpen, ShieldCheck, X, UploadCloud, Play, FileText, Download } from 'lucide-react'
import { cn } from '@/shared/lib/utils'
import { useReevuChat } from '@/platform/ai-runtime/useReevuChat'
import { downloadReevuExport } from '@/platform/ai-runtime/reevu-export'
import { ReevuModelPicker } from '@/platform/ai-runtime/ReevuModelPicker'
import { contextScopeLabel } from '@/platform/ai-runtime/reevu-chat-stream'
import { ProposalReviewModal } from '@/components/ai/ProposalReviewModal'
import { UsageFuelGauge } from '@/components/ai/UsageFuelGauge'
import { ReevuComposer } from '@/components/ai/ReevuComposer'
import { ReevuMessageBubble } from '@/components/ai/ReevuMessageBubble'
import ReevuWorkbenchPanel from '@/components/ai/ReevuWorkbenchPanel'
import {
	ReevuApprovalTray,
	ReevuArtifactDrawer,
	ReevuCommandPalette,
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

export function ReevuChat() {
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
		selectedProvider,
		selectedModel,
		setModelSelection,
		messagesEndRef,
		sendMessage,
		clearHistory,
		addAttachments,
		removeAttachment,
		voice
	} = useReevuChat()

	const [reviewProposalId, setReviewProposalId] = React.useState<number | null>(null)
	const [serverApprovalGates, setServerApprovalGates] = React.useState<ReevuApprovalGateServerState[]>([])
	const [serverToolRegistry, setServerToolRegistry] = React.useState<ReevuToolDefinition[]>([])
	const [serverPlaybooks, setServerPlaybooks] = React.useState<ReevuPlaybook[]>([])
	const [isCommandOpen, setIsCommandOpen] = React.useState(false)
	const [isArtifactDrawerOpen, setIsArtifactDrawerOpen] = React.useState(false)
	const [isApprovalTrayOpen, setIsApprovalTrayOpen] = React.useState(false)
	const [busyWorkbenchAction, setBusyWorkbenchAction] = React.useState<string | null>(null)
	const inputRef = useRef<HTMLTextAreaElement>(null)
	const workbenchState = React.useMemo(() => buildReevuWorkbenchState(messages), [messages])
	const syncedWorkbenchState = React.useMemo(
		() => applyReevuApprovalGateServerState(workbenchState, serverApprovalGates),
		[serverApprovalGates, workbenchState],
	)
	const displayWorkbenchState = React.useMemo(() => ({
		...syncedWorkbenchState,
		toolRegistry: serverToolRegistry.length > 0 ? serverToolRegistry : syncedWorkbenchState.toolRegistry,
		playbooks: serverPlaybooks.length > 0 ? serverPlaybooks : syncedWorkbenchState.playbooks,
	}), [serverPlaybooks, serverToolRegistry, syncedWorkbenchState])
	const pendingApprovalCount = syncedWorkbenchState.approvalGates.filter(gate => (
		!['approved', 'rejected', 'reviewed', 'cancelled'].includes(gate.status)
	)).length

	React.useEffect(() => {
		if (!token) return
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
	}, [token])

	React.useEffect(() => {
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
			messages,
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
	}, [messages, token, workbenchState])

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

	const quickActions = [
		{ icon: FlaskConical, label: 'Active Trials', action: 'Show me active trials' },
		{ icon: BarChart3, label: 'Top Performers', action: 'Which germplasm has best yield?' },
		{ icon: Dna, label: 'Crossing Suggestions', action: 'Suggest crossing parents for disease resistance' },
		{ icon: TrendingUp, label: 'Genetic Gain', action: 'Calculate genetic gain for my program' },
		{ icon: Wheat, label: 'Variety Comparison', action: 'Compare top 5 varieties by yield' },
		{ icon: Microscope, label: 'QTL Analysis', action: 'Explain QTL mapping for beginners' },
	]
	const scopeNote = contextScopeLabel(messages.length)

	return (
		<div className="flex flex-col h-[calc(100dvh-3rem)]">
			<div className="flex items-center justify-between px-4 h-12 border-b border-slate-200/80 dark:border-slate-800/80 bg-white/60 dark:bg-slate-950/60 backdrop-blur-sm flex-shrink-0">
				<div className="flex items-center gap-3 min-w-0">
					<button
						onClick={() => navigate(-1)}
						className="p-1.5 rounded-md text-slate-400 hover:text-slate-600 hover:bg-slate-100 dark:hover:text-slate-300 dark:hover:bg-slate-800 transition-colors"
						title="Go back"
					>
						<ArrowLeft className="h-4 w-4" />
					</button>
					<ReevuLogo className="w-6 h-6 flex-shrink-0" />
					<div className="min-w-0">
						<div className="flex items-center gap-1.5">
							<h1 className="text-sm font-semibold text-slate-900 dark:text-slate-100">REEVU</h1>
							<div
								className={cn(
									'w-1.5 h-1.5 rounded-full flex-shrink-0',
									isProcessing
										? 'bg-amber-400 animate-pulse'
										: effectiveBackend.ready
											? 'bg-emerald-500'
											: 'bg-slate-300 dark:bg-slate-600'
								)}
							/>
						</div>
						<p className="text-[10px] tracking-wide text-slate-400 dark:text-slate-500 truncate" title={effectiveBackend.ready ? effectiveBackend.name : 'Not configured'}>
							Reason · Evidence · Evaluation · Validation · Unit
						</p>
					</div>
				</div>
				<div className="flex items-center gap-1">
					<button
						onClick={() => navigate('/reevu/cases')}
						className="hidden items-center gap-1.5 rounded-full border border-slate-200 bg-white/70 px-2.5 py-1.5 text-[11px] font-medium text-slate-500 transition hover:border-emerald-200 hover:bg-emerald-50 hover:text-emerald-700 dark:border-slate-800 dark:bg-slate-950/50 dark:text-slate-400 dark:hover:border-emerald-900 dark:hover:bg-emerald-950/30 dark:hover:text-emerald-300 sm:inline-flex"
						title="Open REEVU case files"
					>
						<Archive className="h-3.5 w-3.5" />
						Cases
					</button>
					{displayWorkbenchState.caseFile && (
						<button
							onClick={() => navigate(`/reevu/cases/${encodeURIComponent(displayWorkbenchState.caseFile!.id)}`)}
							className="hidden items-center gap-1.5 rounded-full border border-slate-200 bg-white/70 px-2.5 py-1.5 text-[11px] font-medium text-slate-500 transition hover:border-emerald-200 hover:bg-emerald-50 hover:text-emerald-700 dark:border-slate-800 dark:bg-slate-950/50 dark:text-slate-400 dark:hover:border-emerald-900 dark:hover:bg-emerald-950/30 dark:hover:text-emerald-300 md:inline-flex"
							title="Open case dossier"
						>
							<FileText className="h-3.5 w-3.5" />
							Dossier
						</button>
					)}
					<button
						onClick={() => setIsArtifactDrawerOpen(true)}
						className="hidden items-center gap-1.5 rounded-full border border-slate-200 bg-white/70 px-2.5 py-1.5 text-[11px] font-medium text-slate-500 transition hover:border-emerald-200 hover:bg-emerald-50 hover:text-emerald-700 dark:border-slate-800 dark:bg-slate-950/50 dark:text-slate-400 dark:hover:border-emerald-900 dark:hover:bg-emerald-950/30 dark:hover:text-emerald-300 lg:inline-flex"
						title="Open artifact drawer"
					>
						<PanelRightOpen className="h-3.5 w-3.5" />
						{displayWorkbenchState.artifacts.length}
					</button>
					<button
						onClick={() => setIsApprovalTrayOpen(true)}
						className="hidden items-center gap-1.5 rounded-full border border-amber-200 bg-amber-50 px-2.5 py-1.5 text-[11px] font-medium text-amber-800 transition hover:bg-amber-100 dark:border-amber-900/70 dark:bg-amber-950/30 dark:text-amber-200 md:inline-flex"
						title="Open approval tray"
					>
						<ShieldCheck className="h-3.5 w-3.5" />
						{pendingApprovalCount}
					</button>
					<button
						onClick={() => setIsCommandOpen(true)}
						className="p-1.5 rounded-md text-slate-400 hover:text-slate-600 hover:bg-slate-100 dark:hover:text-slate-300 dark:hover:bg-slate-800 transition-colors"
						title="Open REEVU command palette"
					>
						<Command className="h-3.5 w-3.5" />
					</button>
					<UsageFuelGauge />
					{/* Q7: context budget ring — 20px, conic fill of stored history. */}
					<div
						className="h-5 w-5 rounded-full"
						title={`Context: last 10 of ${messages.length} messages sent; full history kept for audit`}
						aria-label={`Context budget: ${messages.length} messages stored`}
						style={{
							background: `conic-gradient(#10b981 ${Math.min(100, Math.round((Math.min(messages.length, 100) / 100) * 100))}% 0%, rgba(148,163,184,0.25) 0% 100%)`,
							WebkitMask: 'radial-gradient(circle, transparent 55%, black 56%)',
							mask: 'radial-gradient(circle, transparent 55%, black 56%)',
						}}
					/>
					<ReevuModelPicker
						status={backendStatus}
						selection={{ provider: selectedProvider, model: selectedModel }}
						onSelect={({ provider, model }) => setModelSelection(provider, model)}
						isProcessing={isProcessing}
					/>
					<button
						onClick={clearHistory}
						className="p-1.5 rounded-md text-slate-400 hover:text-slate-600 hover:bg-slate-100 dark:hover:text-slate-300 dark:hover:bg-slate-800 transition-colors"
						title="Clear history"
					>
						<Trash2 className="h-3.5 w-3.5" />
					</button>
					<button
						onClick={() => {
							if (!downloadReevuExport(messages)) toast.info('Nothing to export yet')
						}}
						className="p-1.5 rounded-md text-slate-400 hover:text-slate-600 hover:bg-slate-100 dark:hover:text-slate-300 dark:hover:bg-slate-800 transition-colors"
						title="Export chat as Markdown"
					>
						<Download className="h-3.5 w-3.5" />
					</button>
					{isSuperuser && (
						<button
							onClick={() => navigate('/ai-settings')}
							className="p-1.5 rounded-md text-slate-400 hover:text-slate-600 hover:bg-slate-100 dark:hover:text-slate-300 dark:hover:bg-slate-800 transition-colors"
							title="AI Settings"
						>
							<Settings className="h-3.5 w-3.5" />
						</button>
					)}
				</div>
			</div>

			{!effectiveBackend.ready && isSuperuser && (
				<button
					onClick={() => navigate('/ai-settings')}
					className="flex items-center gap-2 px-4 py-2.5 bg-amber-50 dark:bg-amber-950/30 border-b border-amber-100 dark:border-amber-900/40 text-left group transition-colors hover:bg-amber-100/80 dark:hover:bg-amber-950/50"
				>
					<KeyRound className="h-3.5 w-3.5 text-amber-500 flex-shrink-0" />
					<span className="text-xs text-amber-700 dark:text-amber-400">Configure REEVU in AI Settings to enable a managed provider</span>
					<span className="text-xs text-amber-500 group-hover:text-amber-600 ml-auto flex-shrink-0">→</span>
				</button>
			)}

			{!effectiveBackend.ready && !isSuperuser && (
				<div className="flex items-center gap-2 px-4 py-2.5 bg-amber-50 dark:bg-amber-950/30 border-b border-amber-100 dark:border-amber-900/40">
					<KeyRound className="h-3.5 w-3.5 text-amber-500 flex-shrink-0" />
					<span className="text-xs text-amber-700 dark:text-amber-400">No AI model is available yet — an admin needs to configure a provider first</span>
				</div>
			)}

			<div className="min-h-0 flex-1 overflow-hidden bg-[radial-gradient(circle_at_top_left,_rgba(16,185,129,0.08),_transparent_30%),linear-gradient(180deg,_rgba(248,250,252,0.86),_rgba(255,255,255,0.96))] dark:bg-[radial-gradient(circle_at_top_left,_rgba(16,185,129,0.14),_transparent_30%),linear-gradient(180deg,_rgba(2,6,23,0.98),_rgba(15,23,42,0.98))]">
				<div className="grid h-full min-h-0 grid-cols-1 lg:grid-cols-[minmax(0,1fr)_390px] xl:grid-cols-[minmax(0,1fr)_420px] 2xl:grid-cols-[minmax(0,1fr)_460px]">
					<section className="min-h-0 overflow-y-auto overscroll-contain">
						{messages.length === 0 ? (
							<div className="flex min-h-full flex-col items-center justify-center px-6 py-12">
								<div className="w-20 h-20 rounded-2xl bg-emerald-50 dark:bg-emerald-950/30 flex items-center justify-center mb-6">
									<ReevuLogo className="w-10 h-10 opacity-60" />
								</div>
								<h2 className="text-lg font-semibold text-slate-800 dark:text-slate-200 mb-1">REEVU Agentic Workspace</h2>
								<p className="text-[10px] tracking-[0.15em] uppercase text-slate-400 dark:text-slate-500 mb-3">Reason · Evidence · Evaluation · Validation · Unit</p>
								<p className="text-sm text-slate-500 dark:text-slate-400 mb-8 text-center max-w-md">Ask a question, attach local context, or switch modes when you want REEVU to research, compare, or validate a decision path.</p>
								<div
									onDragOver={(event) => event.preventDefault()}
									onDrop={(event) => {
										event.preventDefault()
										void addAttachments(event.dataTransfer.files)
										inputRef.current?.focus()
									}}
									className="mb-5 w-full max-w-lg rounded-2xl border border-dashed border-emerald-200 bg-emerald-50/55 px-4 py-4 text-center text-xs leading-relaxed text-emerald-800 transition hover:bg-emerald-50 dark:border-emerald-900/60 dark:bg-emerald-950/20 dark:text-emerald-200"
								>
									<UploadCloud className="mx-auto mb-2 h-5 w-5" />
									Drop CSVs, PDFs, notes, or protocol drafts here. Uploads stay task context until formally ingested.
								</div>
								<div className="grid grid-cols-2 sm:grid-cols-3 gap-2 max-w-lg w-full">
									{quickActions.map((a) => (
										<button
											key={a.label}
											onClick={() => { setInput(a.action); inputRef.current?.focus() }}
											className="flex items-center gap-2 px-3 py-2.5 rounded-lg border border-slate-200 dark:border-slate-800 text-left text-xs text-slate-600 dark:text-slate-400 hover:bg-slate-50 dark:hover:bg-slate-900 hover:border-slate-300 dark:hover:border-slate-700 transition-colors"
										>
											<a.icon className="h-3.5 w-3.5 text-slate-400 dark:text-slate-500 flex-shrink-0" />
											<span className="truncate">{a.label}</span>
										</button>
									))}
								</div>
							</div>
						) : (
							<div className="max-w-3xl mx-auto px-4 py-4 space-y-4">
								{scopeNote && (
									<div className="flex justify-center">
										<span className="rounded-full border border-slate-200 bg-white/70 px-2.5 py-1 text-[10px] text-slate-500 dark:border-slate-800 dark:bg-slate-950/60 dark:text-slate-400" title="Full history is kept for audit; only the recent tail is sent as model context">
											{scopeNote} · full history kept for audit
										</span>
									</div>
								)}
								{messages.map((message, position) => (
									<ReevuMessageBubble
										key={message.id}
										message={message}
										onReview={(id) => setReviewProposalId(id)}
										showProvenance={position === messages.length - 1}
										isStreaming={isProcessing && position === messages.length - 1 && message.role === 'assistant'}
									/>
								))}
								{isProcessing && (
									<div className="flex items-start gap-2.5">
										<div className="flex h-7 w-7 items-center justify-center rounded-full bg-emerald-50 dark:bg-emerald-950/40 flex-shrink-0 mt-0.5">
											<ReevuLogo className="h-4 w-4" />
										</div>
										<div className="flex items-center gap-1.5 pt-2">
											<span className="w-1.5 h-1.5 rounded-full bg-emerald-500/70 animate-[pulse_1.4s_ease-in-out_infinite]" />
											<span className="w-1.5 h-1.5 rounded-full bg-emerald-500/70 animate-[pulse_1.4s_ease-in-out_0.2s_infinite]" />
											<span className="w-1.5 h-1.5 rounded-full bg-emerald-500/70 animate-[pulse_1.4s_ease-in-out_0.4s_infinite]" />
											<span className="text-xs text-slate-400 ml-1">Thinking…</span>
										</div>
									</div>
								)}
								<div ref={messagesEndRef} />
							</div>
						)}
					</section>

					<aside className="hidden min-h-0 overflow-y-auto border-l border-slate-200/80 bg-white/40 dark:border-slate-800/80 dark:bg-slate-950/40 lg:block">
						<ReevuWorkbenchPanel
							state={displayWorkbenchState}
							onApprovalDecision={handleApprovalDecision}
						/>
					</aside>
				</div>
			</div>

			{messages.length > 0 && (
				<div className="px-4 py-2 border-t border-slate-100 dark:border-slate-800/80">
					<div className="max-w-3xl mx-auto flex gap-2 overflow-x-auto pb-0.5">
						{quickActions.map((a) => (
							<button
								key={a.label}
								onClick={() => { setInput(a.action); inputRef.current?.focus() }}
								className="flex-shrink-0 flex items-center gap-1.5 px-2.5 py-1 text-[11px] text-slate-500 dark:text-slate-400 border border-slate-200 dark:border-slate-800 rounded-full hover:bg-slate-50 dark:hover:bg-slate-900 transition-colors"
							>
								<a.icon className="h-3 w-3" />
								{a.label}
							</button>
						))}
					</div>
				</div>
			)}

			<div className="px-4 py-1 border-t border-slate-100 dark:border-slate-800/80 bg-slate-50/50 dark:bg-slate-900/50">
				<p className="flex items-center justify-center gap-1 text-[10px] text-slate-400 dark:text-slate-600">
					<Info className="h-2.5 w-2.5" />
					AI can make mistakes · Verify with a specialist
					{scopeNote ? ` · ${scopeNote}` : ''}
				</p>
			</div>

			<div className="px-4 pb-4 pt-2 bg-white dark:bg-slate-950">
				<div className="max-w-3xl mx-auto">
					<ReevuComposer
						ref={inputRef}
						input={input}
						setInput={setInput}
						isProcessing={isProcessing}
						onSend={sendMessage}
						voice={voice}
						agentMode={agentMode}
						onAgentModeChange={setAgentMode}
						attachments={pendingAttachments}
						onAttachFiles={addAttachments}
						onRemoveAttachment={removeAttachment}
					/>
				</div>
			</div>

			<ReevuCommandPalette
				isOpen={isCommandOpen}
				onClose={() => setIsCommandOpen(false)}
				commands={[
					{
						label: 'Open Case Files',
						detail: 'Search and reopen past REEVU advisory cases.',
						action: () => navigate('/reevu/cases'),
					},
					...(displayWorkbenchState.caseFile ? [{
						label: 'Open Current Dossier',
						detail: 'Review evidence, artifacts, approvals, and decisions for this case.',
						action: () => navigate(`/reevu/cases/${encodeURIComponent(displayWorkbenchState.caseFile!.id)}`),
					}] : []),
					{
						label: 'Compare Varieties',
						detail: 'Prime REEVU for an executable comparison playbook.',
						action: () => { setInput('Compare these varieties using trial, phenotype, and seed operations evidence.'); inputRef.current?.focus() },
					},
					{
						label: 'Validate Recommendation',
						detail: 'Ask REEVU to pressure-test evidence, assumptions, and trust gaps.',
						action: () => { setInput('Validate this recommendation before operational use. Identify evidence, gaps, and approval needs.'); inputRef.current?.focus() },
					},
					{
						label: 'Open Artifact Drawer',
						detail: 'Inspect uploads, generated packets, tables, maps, drafts, and recommendations.',
						action: () => setIsArtifactDrawerOpen(true),
					},
					{
						label: 'Open Approval Tray',
						detail: 'Review high-impact gates and execution-control receipts.',
						action: () => setIsApprovalTrayOpen(true),
					},
				]}
			/>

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
		</div>
	)
}

export default ReevuChat
