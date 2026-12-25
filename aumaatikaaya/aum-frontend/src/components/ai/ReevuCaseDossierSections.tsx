import * as React from 'react'
import { CheckCircle2, Layers, Lock, UploadCloud } from 'lucide-react'

import type {
	ReevuCaseArtifactServer,
	ReevuCaseDossierServer,
	ReevuConnectorToolServer,
} from '@/lib/reevu-workbench-api'
import { cn } from '@/shared/lib/utils'

export function formatDossierLabel(value: string): string {
	return value.replace(/[._-]/g, ' ').replace(/\b\w/g, character => character.toUpperCase())
}

export function formatDossierDate(value?: string | null): string {
	if (!value) return 'Not captured'
	return new Date(value).toLocaleString([], {
		month: 'short',
		day: 'numeric',
		hour: '2-digit',
		minute: '2-digit',
	})
}

function dossierChipClasses(value: string): string {
	const normalized = value.toLowerCase()
	if (normalized.includes('trusted') || normalized.includes('approved') || normalized.includes('completed') || normalized.includes('queued')) {
		return 'border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-900/70 dark:bg-emerald-950/30 dark:text-emerald-300'
	}
	if (normalized.includes('partial') || normalized.includes('open') || normalized.includes('planned')) {
		return 'border-sky-200 bg-sky-50 text-sky-700 dark:border-sky-900/70 dark:bg-sky-950/30 dark:text-sky-300'
	}
	if (normalized.includes('review') || normalized.includes('required') || normalized.includes('blocked') || normalized.includes('pending')) {
		return 'border-amber-200 bg-amber-50 text-amber-800 dark:border-amber-900/70 dark:bg-amber-950/30 dark:text-amber-200'
	}
	if (normalized.includes('failed') || normalized.includes('rejected') || normalized.includes('missing')) {
		return 'border-rose-200 bg-rose-50 text-rose-700 dark:border-rose-900/70 dark:bg-rose-950/30 dark:text-rose-300'
	}
	return 'border-slate-200 bg-slate-50 text-slate-700 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300'
}

export function DossierSection({
	title,
	eyebrow,
	icon,
	children,
	className,
}: {
	title: string
	eyebrow?: string
	icon: React.ReactNode
	children: React.ReactNode
	className?: string
}) {
	return (
		<section className={cn('rounded-[1.35rem] border border-slate-200/80 bg-white/76 p-5 shadow-sm backdrop-blur dark:border-slate-800/80 dark:bg-slate-950/58', className)}>
			<div className="mb-4 flex items-start gap-3">
				<div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-emerald-200/80 bg-emerald-50 text-emerald-700 dark:border-emerald-900/60 dark:bg-emerald-950/30 dark:text-emerald-300">
					{icon}
				</div>
				<div>
					{eyebrow && <p className="text-[10px] font-semibold uppercase tracking-[0.24em] text-slate-400 dark:text-slate-500">{eyebrow}</p>}
					<h2 className="text-base font-semibold text-slate-950 dark:text-slate-50">{title}</h2>
				</div>
			</div>
			{children}
		</section>
	)
}

export function DossierMetric({ label, value }: { label: string; value: React.ReactNode }) {
	return (
		<div className="rounded-xl border border-slate-200/80 bg-slate-50/80 px-3 py-2 dark:border-slate-800 dark:bg-slate-900/50">
			<dt className="text-[10px] font-semibold uppercase tracking-wide text-slate-400 dark:text-slate-500">{label}</dt>
			<dd className="mt-1 text-sm font-semibold text-slate-900 dark:text-slate-100">{value}</dd>
		</div>
	)
}

export function DossierChip({ value }: { value: string }) {
	return (
		<span className={cn('rounded-full border px-2.5 py-1 text-[11px] font-semibold', dossierChipClasses(value))}>
			{formatDossierLabel(value)}
		</span>
	)
}

export function DossierEvidenceSummary({ dossier }: { dossier: ReevuCaseDossierServer }) {
	const latest = dossier.evidence_snapshots[0]
	const summary = dossier.summary
	return (
		<DossierSection title="Evidence Packet" eyebrow="Dossier" icon={<Layers className="h-4 w-4" />}>
			<dl className="grid grid-cols-2 gap-2 sm:grid-cols-4">
				<DossierMetric label="Evidence refs" value={String(summary.evidence_ref_count ?? 0)} />
				<DossierMetric label="Gaps" value={String(summary.gap_count ?? 0)} />
				<DossierMetric label="Snapshots" value={dossier.evidence_snapshots.length} />
				<DossierMetric label="Trust" value={latest ? <DossierChip value={latest.trust_state} /> : 'Missing'} />
			</dl>
			{latest ? (
				<pre className="mt-4 max-h-56 overflow-auto rounded-2xl border border-slate-200 bg-slate-950 p-4 text-xs leading-relaxed text-emerald-100 dark:border-slate-800">
					{JSON.stringify(latest.evidence_envelope, null, 2)}
				</pre>
			) : (
				<p className="rounded-2xl border border-dashed border-slate-200 bg-slate-50 px-4 py-6 text-center text-sm text-slate-500 dark:border-slate-800 dark:bg-slate-900/45 dark:text-slate-400">
					No evidence snapshot has been captured for this case yet.
				</p>
			)}
		</DossierSection>
	)
}

export function DossierArtifactCard({
	artifact,
	isIngested,
	onIngest,
}: {
	artifact: ReevuCaseArtifactServer
	isIngested: boolean
	onIngest: (artifact: ReevuCaseArtifactServer) => void
}) {
	return (
		<article className="rounded-2xl border border-slate-200/80 bg-slate-50/80 p-4 dark:border-slate-800 dark:bg-slate-900/50">
			<div className="flex items-start justify-between gap-3">
				<div className="min-w-0">
					<div className="flex flex-wrap items-center gap-2">
						<h3 className="text-sm font-semibold text-slate-950 dark:text-slate-50">{artifact.title}</h3>
						<DossierChip value={artifact.trust_state} />
					</div>
					<p className="mt-2 text-xs leading-relaxed text-slate-500 dark:text-slate-400">{artifact.detail}</p>
					<p className="mt-2 text-[10px] uppercase tracking-wide text-slate-400 dark:text-slate-500">
						{formatDossierLabel(artifact.kind)} / {formatDossierLabel(artifact.source)}
					</p>
				</div>
				<button
					type="button"
					onClick={() => onIngest(artifact)}
					disabled={isIngested}
					className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-slate-200 bg-white px-3 py-1.5 text-[11px] font-semibold text-slate-600 transition hover:border-emerald-200 hover:bg-emerald-50 hover:text-emerald-700 disabled:cursor-default disabled:border-emerald-200 disabled:bg-emerald-50 disabled:text-emerald-700 dark:border-slate-800 dark:bg-slate-950/60 dark:text-slate-300 dark:hover:border-emerald-900 dark:hover:bg-emerald-950/30 dark:hover:text-emerald-300"
				>
					{isIngested ? <CheckCircle2 className="h-3.5 w-3.5" /> : <UploadCloud className="h-3.5 w-3.5" />}
					{isIngested ? 'Profiled' : 'Ingest'}
				</button>
			</div>
		</article>
	)
}

export function DossierConnectorCard({
	connector,
	onReview,
}: {
	connector: ReevuConnectorToolServer
	onReview: (connector: ReevuConnectorToolServer) => void
}) {
	const isPartial = connector.trust_state === 'partial'

	return (
		<article className="rounded-2xl border border-slate-200/80 bg-slate-50/80 p-4 dark:border-slate-800 dark:bg-slate-900/50">
			<div className="flex items-start justify-between gap-3">
				<div className="min-w-0">
					<h3 className="font-mono text-xs font-semibold text-slate-950 dark:text-slate-50">{connector.display_name}</h3>
					<p className="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">{connector.description}</p>
				</div>
				<DossierChip value={connector.health_status} />
			</div>
			<div className="mt-3 flex flex-wrap gap-1.5">
				<DossierChip value={connector.trust_state} />
				<DossierChip value={connector.owner_domain} />
				<span className="rounded-full border border-slate-200 bg-white/80 px-2.5 py-1 text-[11px] text-slate-500 dark:border-slate-800 dark:bg-slate-950/60 dark:text-slate-400">
					{connector.permissions.join(', ')}
				</span>
			</div>
			{isPartial && (
				<button
					type="button"
					onClick={() => onReview(connector)}
					className="mt-3 inline-flex items-center gap-1.5 rounded-full border border-amber-200 bg-amber-50 px-3 py-1.5 text-[11px] font-semibold text-amber-800 transition hover:bg-amber-100 dark:border-amber-900/70 dark:bg-amber-950/30 dark:text-amber-200"
				>
					<Lock className="h-3.5 w-3.5" />
					Request trust review
				</button>
			)}
		</article>
	)
}
