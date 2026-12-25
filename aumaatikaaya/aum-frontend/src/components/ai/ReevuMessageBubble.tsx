import * as React from 'react'
import { Quote } from 'lucide-react'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import remarkMath from 'remark-math'
import rehypeKatex from 'rehype-katex'
import 'katex/dist/katex.min.css'
import type { ReevuMessage } from '@/platform/ai-runtime/useReevuChat'
import EvidenceTraceCard from '@/components/ai/EvidenceTraceCard'
import { ProposalCard } from '@/components/ai/ProposalCard'
import ReevuExecutionTraceCard from '@/components/ai/ReevuExecutionTraceCard'
import { ReevuLogo } from '@/components/ai/ReevuTrigger'
import ReevuRunTimelineCard from '@/components/ai/ReevuRunTimelineCard'
import ReevuSafeFailureCard from '@/components/ai/ReevuSafeFailureCard'
import { ReevuMessageContextPills } from '@/components/ai/ReevuMessageContextPills'
import { ReevuToolResults } from './ReevuTools'
import { CopyButton } from '@/components/ui/copy-button'

type ReevuMessageBubbleProps = {
	message: ReevuMessage
	onReview?: (id: number) => void
	onQuote?: () => void
	/** Q13: show provider/model provenance only on the last assistant bubble. */
	showProvenance?: boolean
	showMissingTrace?: boolean
	/** Q14: streaming in-flight styling for the pending assistant message. */
	isStreaming?: boolean
}

function evidencePills(message: ReevuMessage): string[] {
	// Q5: per-turn evidence pills — counts, not raw lists.
	const pills: string[] = []
	const runEvents = message.metadata?.run_events ?? []
	let evidence = 0
	let calcs = 0
	let gaps = 0
	let approvals = 0
	for (const event of runEvents) {
		if (typeof event.evidence_count === 'number') evidence += event.evidence_count
		if (typeof event.calculation_count === 'number') calcs += event.calculation_count
		if (event.missing_evidence_signals?.length) gaps += event.missing_evidence_signals.length
		if (event.approval_required || event.approval_id) approvals += 1
	}
	const envelope = message.metadata?.evidence_envelope as
		| { evidence_refs?: unknown[]; calculation_steps?: unknown[] }
		| undefined
	if (evidence === 0 && Array.isArray(envelope?.evidence_refs)) evidence = envelope.evidence_refs.length
	if (calcs === 0 && Array.isArray(envelope?.calculation_steps)) calcs = envelope.calculation_steps.length
	if (evidence > 0) pills.push(`${evidence} evidence`)
	if (calcs > 0) pills.push(`${calcs} calcs`)
	if (gaps > 0) pills.push(`${gaps} gaps`)
	if (approvals > 0) pills.push(`${approvals} approvals`)
	return pills
}

export function ReevuMessageBubble({ message, onReview, onQuote, showProvenance = true, showMissingTrace = true, isStreaming = false }: ReevuMessageBubbleProps) {
	const isUser = message.role === 'user'

	if (isUser) {
		return (
			<div className="flex justify-end">
				<div className="min-w-0 max-w-[90%] rounded-2xl rounded-br-md px-4 py-3 bg-emerald-700 sm:max-w-[75%] text-white shadow-sm">
					<p className="text-sm leading-relaxed whitespace-pre-wrap [overflow-wrap:anywhere]">{message.content}</p>
					<ReevuMessageContextPills metadata={message.metadata} />
					<span className="mt-1.5 flex items-center justify-end gap-1 text-right text-[9px] opacity-60">
						{message.timestamp.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}
						<CopyButton value={message.content} label="message" className="h-5 w-5 text-white hover:bg-white/10 hover:text-white" />
					</span>
				</div>
			</div>
		)
	}

	return (
		<div data-message-id={onQuote ? message.id : undefined} className="flex items-start gap-2 sm:gap-3">
			<div className="flex h-7 w-7 items-center justify-center rounded-full bg-emerald-50 dark:bg-emerald-950/40 flex-shrink-0 mt-0.5">
				<ReevuLogo className="h-4 w-4" />
			</div>
			<div className="min-w-0 flex-1">
				<div className={`reevu-markdown [overflow-wrap:anywhere] text-sm leading-relaxed text-slate-800 dark:text-slate-200 ${isStreaming ? 'animate-pulse' : ''}`}>
					<ReevuToolResults results={message.metadata?.tool_results} />
					<ReevuRunTimelineCard events={message.metadata?.run_events} />
					{showMissingTrace && (message.metadata?.run_events ?? []).length === 0 && !isStreaming && !message.metadata?.evidence_envelope && (
						<p className="mb-2 text-[11px] italic text-slate-400 dark:text-slate-500">
							No run trace recorded for this answer.
						</p>
					)}
					<div data-aui-quote-selectable={onQuote ? "" : undefined}>
						<ReactMarkdown
							remarkPlugins={[remarkGfm, remarkMath]}
							rehypePlugins={[rehypeKatex]}
							components={{
								img: () => null,
								h1: ({ children }) => <h1 className="text-base font-bold mt-3 mb-1.5">{children}</h1>,
								h2: ({ children }) => <h2 className="text-sm font-bold mt-2.5 mb-1">{children}</h2>,
								h3: ({ children }) => <h3 className="text-sm font-semibold mt-2 mb-0.5">{children}</h3>,
								p: ({ children }) => <p className="mb-2 last:mb-0">{children}</p>,
								ul: ({ children }) => <ul className="list-disc pl-4 mb-2 space-y-0.5">{children}</ul>,
								ol: ({ children }) => <ol className="list-decimal pl-4 mb-2 space-y-0.5">{children}</ol>,
								li: ({ children }) => React.createElement('li', { className: 'text-sm' }, children),
								code: ({ className, children }) => {
									const isInline = !className
									return isInline ? (
										<code className="bg-slate-100 dark:bg-slate-800 px-1 py-0.5 rounded text-xs font-mono text-emerald-700 dark:text-emerald-400">{children}</code>
									) : (
										<code className="block bg-slate-100 dark:bg-slate-800 p-3 rounded-lg text-xs font-mono overflow-x-auto my-2">{children}</code>
									)
								},
								pre: ({ children }) => <pre className="bg-slate-100 dark:bg-slate-800 p-3 rounded-lg text-xs overflow-x-auto my-2">{children}</pre>,
								table: ({ children }) => (
									<div className="overflow-x-auto my-2 rounded-lg border border-slate-200 dark:border-slate-700">
										<table className="min-w-full text-xs">{children}</table>
									</div>
								),
								thead: ({ children }) => <thead className="bg-slate-50 dark:bg-slate-800">{children}</thead>,
								tbody: ({ children }) => <tbody className="divide-y divide-slate-100 dark:divide-slate-800">{children}</tbody>,
								tr: ({ children }) => <tr>{children}</tr>,
								th: ({ children }) => <th className="px-3 py-2 text-left font-semibold text-slate-600 dark:text-slate-400">{children}</th>,
								td: ({ children }) => <td className="px-3 py-2">{children}</td>,
								a: ({ href, children }) => (
									<a href={href} target="_blank" rel="noopener noreferrer" className="text-emerald-600 dark:text-emerald-400 underline decoration-emerald-300/50 hover:decoration-emerald-500 transition-colors">
										{children}
									</a>
								),
								strong: ({ children }) => <strong className="font-semibold">{children}</strong>,
								em: ({ children }) => <em className="italic">{children}</em>,
								blockquote: ({ children }) => (
									<blockquote className="border-l-2 border-emerald-300 dark:border-emerald-700 pl-3 my-2 text-slate-600 dark:text-slate-400">{children}</blockquote>
								),
								hr: () => <hr className="my-3 border-slate-200 dark:border-slate-800" />,
							}}
						>
							{message.content}
						</ReactMarkdown>
					</div>
				</div>

				{message.metadata?.provider && showProvenance && (
					<p className="mt-2 text-xs text-slate-500 [overflow-wrap:anywhere] dark:text-slate-400">
						{message.metadata.provider}{message.metadata.model ? ` · ${message.metadata.model}` : ''}
					</p>
				)}

				{(() => {
					const pills = evidencePills(message)
					if (pills.length === 0) return null
					return (
						<div className="flex flex-wrap gap-1 mt-1.5" aria-label="Turn evidence summary">
							{pills.map(pill => (
								<span key={pill} className="text-[9px] px-1.5 py-0.5 rounded-full border border-slate-200 bg-white/70 text-slate-500 dark:border-slate-800 dark:bg-slate-950/60 dark:text-slate-400">
									{pill}
								</span>
							))}
						</div>
					)
				})()}

				{message.metadata?.sources && message.metadata.sources.length > 0 && (
					<div className="flex flex-wrap gap-1 mt-1.5">
						{message.metadata.sources.slice(0, 5).map((source, i) => (
							<span key={i} className="text-[9px] px-1.5 py-0.5 bg-slate-100 dark:bg-slate-800 text-slate-500 dark:text-slate-400 rounded-md">
								{source.doc_type}: {source.title || source.doc_id}
							</span>
						))}
					</div>
				)}

				<span className="mt-1 flex items-center gap-1 text-[9px] text-slate-400 dark:text-slate-600">
					{message.timestamp.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}
					<CopyButton value={message.content} label="message" className="h-5 w-5" />
					{onQuote && (
						<button
							type="button"
							onClick={onQuote}
							className="grid size-11 place-items-center rounded-lg text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
							aria-label="Quote reply"
							title="Quote reply"
						>
							<Quote className="size-4" />
						</button>
					)}
				</span>

				{message.metadata?.evidence_envelope && (
					<EvidenceTraceCard envelope={message.metadata.evidence_envelope} />
				)}

				{(message.metadata?.retrieval_audit || message.metadata?.plan_execution_summary) && (
					<ReevuExecutionTraceCard
						retrievalAudit={message.metadata?.retrieval_audit}
						planExecutionSummary={message.metadata?.plan_execution_summary}
					/>
				)}

				{message.metadata?.safe_failure && (
					<ReevuSafeFailureCard safeFailure={message.metadata.safe_failure} />
				)}

				{message.metadata?.proposal && onReview && (
					<ProposalCard
						proposal={message.metadata.proposal}
						onReview={onReview}
					/>
				)}
			</div>
		</div>
	)
}
