import { forwardRef, useCallback, useEffect, useRef, useState } from 'react'
import type { KeyboardEvent } from 'react'
import { ArrowUp, ChevronDown, FileText, Image as ImageIcon, Mic, MicOff, Paperclip, X } from 'lucide-react'
import { MAX_ATTACHMENTS, REEVU_ACCEPT } from '@/platform/ai-runtime/reevu-attachments'
import { ReevuTools, type ToolControls } from './ReevuTools'
import { cn } from '@/shared/lib/utils'
import type { ReevuAgentMode, ReevuAttachment } from '@/platform/ai-runtime/useReevuChat'

interface ReevuComposerVoice {
	isListening: boolean
	startListening: () => void
	stopListening: () => void
	isSupported?: boolean
	error?: string | null
}

interface ReevuComposerProps {
	toolControls?: ToolControls
	input: string
	setInput: (value: string) => void
	isProcessing: boolean
	onSend: () => void | Promise<void>
	voice: ReevuComposerVoice
	agentMode: ReevuAgentMode
	onAgentModeChange: (mode: ReevuAgentMode) => void
	attachments: ReevuAttachment[]
	onAttachFiles: (files: FileList | File[]) => void | Promise<void>
	onRemoveAttachment: (attachmentId: string) => void
	placeholder?: string
	compact?: boolean
}

const AGENT_MODES = {
	auto: 'Auto',
	research: 'Research',
	compare: 'Compare',
	validate: 'Validate',
} satisfies Record<ReevuAgentMode, string>

const toolButton = 'grid size-11 shrink-0 place-items-center rounded-xl text-slate-600 transition-colors hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800'

function formatBytes(size: number): string {
	if (size < 1024) return `${size} B`
	if (size < 1024 * 1024) return `${Math.round(size / 1024)} KB`
	return `${(size / (1024 * 1024)).toFixed(1)} MB`
}

export const ReevuComposer = forwardRef<HTMLTextAreaElement, ReevuComposerProps>(
	function ReevuComposer({
		toolControls,
		input,
		setInput,
		isProcessing,
		onSend,
		voice,
		agentMode,
		onAgentModeChange,
		attachments,
		onAttachFiles,
		onRemoveAttachment,
		placeholder = 'Message REEVU…',
		compact = false,
	}, forwardedRef) {
		const fileInputRef = useRef<HTMLInputElement>(null)
		const textareaRef = useRef<HTMLTextAreaElement | null>(null)
		const [isDragging, setIsDragging] = useState(false)
		const reading = attachments.some(file => file.status === 'reading')
		const direct = Boolean(toolControls?.plan.calls.length)
		const agent = toolControls?.allowTools
		const toolsOnly = toolControls?.enabled && !toolControls.codex && !toolControls.advisory
		const usesToolData = direct || agent || toolsOnly
		const canSend = !reading && !isProcessing && (direct || (!toolsOnly && (input.trim().length > 0 || attachments.length > 0)))

		const setTextareaRef = useCallback((node: HTMLTextAreaElement | null) => {
			textareaRef.current = node
			if (typeof forwardedRef === 'function') {
				forwardedRef(node)
			} else if (forwardedRef) {
				forwardedRef.current = node
			}
		}, [forwardedRef])

		useEffect(() => {
			const textarea = textareaRef.current
			if (!textarea) return
			textarea.style.height = 'auto'
			textarea.style.height = `${Math.min(textarea.scrollHeight, compact ? 120 : 168)}px`
		}, [compact, input])

		const handleFiles = useCallback((files: FileList | null) => {
			if (!files || files.length === 0) return
			void onAttachFiles(files)
		}, [onAttachFiles])

		const handleSend = useCallback(() => {
			if (!canSend) return
			void onSend()
		}, [canSend, onSend])

		const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
			if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
				event.preventDefault()
				handleSend()
			}
		}

		return (
			<div
				className={cn(
					'rounded-2xl border bg-white shadow-sm transition-colors dark:bg-slate-900',
					'border-slate-200/80 dark:border-slate-800/80',
					'focus-within:border-emerald-300 focus-within:ring-2 focus-within:ring-emerald-100 dark:focus-within:border-emerald-800 dark:focus-within:ring-emerald-950',
					isDragging && 'border-emerald-400 bg-emerald-50/80 ring-2 ring-emerald-200 dark:bg-emerald-950/20 dark:ring-emerald-900',
				)}
				onDragEnter={(event) => {
					event.preventDefault()
					setIsDragging(true)
				}}
				onDragOver={(event) => {
					event.preventDefault()
					setIsDragging(true)
				}}
				onDragLeave={(event) => {
					event.preventDefault()
					setIsDragging(false)
				}}
				onDrop={(event) => {
					event.preventDefault()
					setIsDragging(false)
					handleFiles(event.dataTransfer.files)
				}}
			>
				<input
					ref={fileInputRef}
					type="file"
					multiple
					accept={REEVU_ACCEPT}
					className="sr-only"
					tabIndex={-1}
					aria-label="Attach files to REEVU"
					onChange={(event) => {
						handleFiles(event.currentTarget.files)
						event.currentTarget.value = ''
					}}
				/>

				{toolControls?.enabled && (
					<ReevuTools key={toolControls.scope} controls={toolControls} attachments={attachments} disabled={isProcessing} />
				)}
				{toolControls?.requestError && <p role="alert" className="px-3 py-1 text-sm text-destructive">{toolControls.requestError}</p>}
				{attachments.length > 0 && (
					<div className="flex max-h-24 flex-wrap gap-1.5 overflow-y-auto border-b border-slate-100 px-2 py-2 dark:border-slate-800/80">
						{attachments.map(attachment => (
							<div
								key={attachment.id}
								className="inline-flex min-w-0 max-w-full flex-wrap items-center gap-1.5 rounded-xl border border-slate-200 bg-slate-50 pl-2 text-xs text-slate-600 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300"
								title={`${attachment.name} (${formatBytes(attachment.size)})`}
							>
								{attachment.mime_type.startsWith('image/') ? (
									<ImageIcon className={cn(
										'h-3.5 w-3.5 flex-shrink-0',
										attachment.status === 'ready' ? 'text-emerald-600 dark:text-emerald-400' : 'text-amber-500',
									)} />
								) : (
									<FileText className={cn(
										'h-3.5 w-3.5 flex-shrink-0',
										attachment.status === 'ready' ? 'text-emerald-600 dark:text-emerald-400' : 'text-amber-500',
									)} />
								)}
								<span className="min-w-0 max-w-44 truncate">{attachment.name}</span>
								<span className="shrink-0 text-slate-500">{formatBytes(attachment.size)}</span>
								{attachment.status === 'reading' && <span role="status">Reading…</span>}
								{attachment.preview && (
									<span className="text-emerald-700 dark:text-emerald-300">
										{usesToolData && attachment.toolFile
											? attachment.toolFile.truncated ? 'Partial data' : 'Data ready'
											: attachment.preview_truncated ? 'Partial preview' : 'Text ready'}
									</span>
								)}
								{attachment.status === 'metadata_only' && (
									<span className="rounded-full bg-amber-100 px-1.5 py-0.5 text-[10px] font-medium text-amber-700 dark:bg-amber-950/40 dark:text-amber-300">
										File info only{attachment.reason && ` · ${attachment.reason}`}
									</span>
								)}
								<button
									type="button"
									onClick={() => onRemoveAttachment(attachment.id)}
									className="grid size-8 shrink-0 place-items-center rounded-lg text-slate-500 transition-colors hover:bg-slate-200 hover:text-slate-800 dark:hover:bg-slate-800 dark:hover:text-slate-100"
									aria-label={`Remove ${attachment.name}`}
								>
									<X className="h-3 w-3" />
								</button>
							</div>
						))}
					</div>
				)}

				<textarea
					ref={setTextareaRef}
					value={input}
					onChange={(event) => setInput(event.target.value)}
					onKeyDown={handleKeyDown}
					aria-label="Message REEVU"
					placeholder={voice.isListening ? 'Listening…' : placeholder}
					rows={1}
					className={cn(
						'block min-h-11 w-full resize-none overflow-y-auto bg-transparent px-3.5 pb-1.5 pt-3 text-base leading-6 text-slate-900 outline-none placeholder:text-slate-500 dark:text-slate-100 dark:placeholder:text-slate-400',
						compact ? 'max-h-[min(120px,24dvh)]' : 'max-h-[min(168px,24dvh)]',
					)}
				/>

				<div className="flex min-w-0 items-center gap-1 px-1.5 pb-1.5">
					<button
						type="button"
						onClick={() => fileInputRef.current?.click()}
						className={toolButton}
						aria-label="Attach files"
						disabled={attachments.length >= MAX_ATTACHMENTS}
						title="Attach files"
					>
						<Paperclip className="size-[1.125rem]" />
					</button>
					<label className="relative min-w-0 shrink">
						<span className="sr-only">Agent mode</span>
						<select
							value={agentMode}
							onChange={(event) => onAgentModeChange(event.target.value as ReevuAgentMode)}
							className="h-11 max-w-full cursor-pointer appearance-none rounded-xl bg-transparent pl-2.5 pr-8 text-base font-medium text-slate-700 hover:bg-slate-100 dark:bg-slate-900 dark:text-slate-200 dark:hover:bg-slate-800 sm:text-sm"
						>
							{Object.entries(AGENT_MODES).map(([mode, label]) => (
								<option key={mode} value={mode}>{label}</option>
							))}
						</select>
						<ChevronDown aria-hidden="true" className="pointer-events-none absolute right-2.5 top-1/2 size-4 -translate-y-1/2 text-slate-500" />
					</label>
					{voice.isSupported !== false && (
						<button
							type="button"
							onClick={voice.isListening ? voice.stopListening : voice.startListening}
							className={cn(toolButton, voice.isListening && 'bg-red-50 text-red-600 dark:bg-red-950/40 dark:text-red-300')}
							aria-label={voice.isListening ? 'Stop voice input' : 'Voice input'}
							title={voice.isListening ? 'Stop voice input' : 'Voice input'}
						>
							{voice.isListening ? <MicOff className="size-[1.125rem]" /> : <Mic className="size-[1.125rem]" />}
						</button>
					)}

					<button
						type="button"
						onClick={handleSend}
						disabled={!canSend}
						title="Send message to REEVU"
						aria-label="Send message to REEVU"
						className="ml-auto flex h-11 shrink-0 items-center justify-center gap-1.5 rounded-xl bg-emerald-700 px-3.5 text-sm font-semibold text-white transition-colors hover:bg-emerald-800 disabled:bg-slate-100 disabled:text-slate-500 dark:bg-emerald-600 dark:hover:bg-emerald-500 dark:disabled:bg-slate-800 dark:disabled:text-slate-400"
					>
						<span>{direct ? 'Run' : 'Send'}</span>
						<ArrowUp className="size-4" />
					</button>
				</div>
				{attachments.length > 0 && (
					<p className="px-3 pb-2 text-xs text-slate-500 dark:text-slate-400">
						{attachments.length}/{MAX_ATTACHMENTS} files · {usesToolData
							? 'Extracted data is sent to the server for this request.'
							: 'Your AI provider receives file previews when you send. Long previews and earlier messages may be shortened.'}
					</p>
				)}
				{voice.error && (
					<p role="status" className="px-3 pb-2 text-xs text-red-600 dark:text-red-300">{voice.error}</p>
				)}
			</div>
		)
	},
)
