import * as React from 'react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { toast } from 'sonner'
import {
  Archive,
  ArrowLeft,
  Clock,
  Database,
  FileText,
  GitBranch,
  Lock,
  Play,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  UploadCloud,
  Wrench,
} from 'lucide-react'

import { ReevuLogo } from '@/components/ai/ReevuTrigger'
import {
  DossierArtifactCard as ArtifactCard,
  DossierChip as Chip,
  DossierConnectorCard as ConnectorCard,
  DossierEvidenceSummary as EvidenceSummary,
  DossierMetric as Metric,
  DossierSection as Section,
  formatDossierDate as formatDate,
  formatDossierLabel as formatLabel,
} from '@/components/ai/ReevuCaseDossierSections'
import {
  getReevuCaseDossier,
  ingestReevuArtifact,
  listReevuPlaybooks,
  requestReevuTrustReview,
  startReevuPlaybookRun,
  uploadReevuArtifactFile,
  type ReevuCaseArtifactServer,
  type ReevuCaseDossierServer,
  type ReevuConnectorToolServer,
  type ReevuPlaybookDefinitionServer,
} from '@/lib/reevu-workbench-api'
import { cn } from '@/shared/lib/utils'
import { useAuthStore } from '@/platform/auth/auth'

export function ReevuCaseDossier() {
  const { caseId } = useParams()
  const decodedCaseId = caseId ? decodeURIComponent(caseId) : ''
  const token = useAuthStore(state => state.token)
  const navigate = useNavigate()
  const [dossier, setDossier] = React.useState<ReevuCaseDossierServer | null>(null)
  const [playbooks, setPlaybooks] = React.useState<ReevuPlaybookDefinitionServer[]>([])
  const [isLoading, setIsLoading] = React.useState(false)
  const [busyKey, setBusyKey] = React.useState<string | null>(null)
  const [error, setError] = React.useState<string | null>(null)
  const uploadInputRef = React.useRef<HTMLInputElement>(null)

  const loadDossier = React.useCallback((signal?: AbortSignal) => {
    if (!token || !decodedCaseId) return Promise.resolve()
    setIsLoading(true)
    setError(null)
    return getReevuCaseDossier({ token, caseId: decodedCaseId, signal })
      .then(setDossier)
      .catch((err) => {
        if (signal?.aborted) return
        setError(err instanceof Error ? err.message : 'Unable to load REEVU dossier.')
      })
      .finally(() => {
        if (!signal?.aborted) setIsLoading(false)
      })
  }, [decodedCaseId, token])

  React.useEffect(() => {
    if (!token) {
      setError('Sign in to view REEVU dossiers.')
      return
    }
    const controller = new AbortController()
    void loadDossier(controller.signal)
    void listReevuPlaybooks({ token }).then(setPlaybooks).catch(() => undefined)
    return () => controller.abort()
  }, [loadDossier, token])

  const ingestedArtifacts = React.useMemo(() => new Set(
    dossier?.artifact_ingestions.map(ingestion => ingestion.artifact_id) ?? [],
  ), [dossier?.artifact_ingestions])

  const handleArtifactIngest = async (artifact: ReevuCaseArtifactServer) => {
    if (!token || !decodedCaseId) return
    setBusyKey(`artifact:${artifact.artifact_id}`)
    try {
      await ingestReevuArtifact({
        token,
        caseId: decodedCaseId,
        artifact: {
          artifact_id: artifact.artifact_id,
          kind: artifact.kind,
          file_name: artifact.title,
          source: artifact.source === 'user' ? 'user' : 'reevu',
          metadata: {
            case_artifact_id: artifact.id,
            detail: artifact.detail,
            original_trust_state: artifact.trust_state,
          },
        },
      })
      toast.success('Artifact profiled as REEVU task context')
      await loadDossier()
    } catch (err) {
      toast.error(err instanceof Error ? err.message : 'Artifact ingestion failed')
    } finally {
      setBusyKey(null)
    }
  }

  const handlePlaybookStart = async (playbookId: string) => {
    if (!token || !decodedCaseId) return
    setBusyKey(`playbook:${playbookId}`)
    try {
      await startReevuPlaybookRun({ token, caseId: decodedCaseId, playbookId })
      toast.success('REEVU playbook run planned')
      await loadDossier()
    } catch (err) {
      toast.error(err instanceof Error ? err.message : 'Unable to start playbook')
    } finally {
      setBusyKey(null)
    }
  }

  const handleTrustReview = async (connector: ReevuConnectorToolServer) => {
    if (!token) return
    setBusyKey(`trust:${connector.connector_id}`)
    try {
      await requestReevuTrustReview({
        token,
        surfaceId: connector.connector_id,
        surfaceName: connector.display_name,
        fromState: connector.trust_state,
        requestedState: 'trusted',
        runtimeEvidence: {
          health_status: connector.health_status,
          capability_id: connector.capability_id,
        },
      })
      toast.success('Trust review recorded; runtime trust was not promoted')
      await loadDossier()
    } catch (err) {
      toast.error(err instanceof Error ? err.message : 'Unable to request trust review')
    } finally {
      setBusyKey(null)
    }
  }

  const handleCaseUpload = async (files: FileList | null) => {
    if (!token || !decodedCaseId || !files || files.length === 0) return
    const file = files[0]
    setBusyKey(`upload:${file.name}`)
    try {
      await uploadReevuArtifactFile({ token, caseId: decodedCaseId, file })
      toast.success('File uploaded and profiled as REEVU task context')
      await loadDossier()
    } catch (err) {
      toast.error(err instanceof Error ? err.message : 'File upload failed')
    } finally {
      setBusyKey(null)
      if (uploadInputRef.current) uploadInputRef.current.value = ''
    }
  }

  if (isLoading && !dossier) {
    return (
      <div className="flex min-h-[calc(100dvh-3rem)] items-center justify-center bg-slate-50 text-sm text-slate-500 dark:bg-slate-950 dark:text-slate-400">
        Loading REEVU dossier...
      </div>
    )
  }

  if (error && !dossier) {
    return (
      <div className="flex min-h-[calc(100dvh-3rem)] items-center justify-center bg-slate-50 px-5 dark:bg-slate-950">
        <div className="max-w-md rounded-3xl border border-rose-200 bg-rose-50 p-6 text-center text-rose-700 dark:border-rose-900/70 dark:bg-rose-950/30 dark:text-rose-200">
          <p className="font-semibold">Could not open dossier</p>
          <p className="mt-2 text-sm">{error}</p>
          <Link to="/reevu/cases" className="mt-4 inline-flex rounded-full border border-rose-200 bg-white px-4 py-2 text-sm font-semibold dark:border-rose-900 dark:bg-slate-950/50">
            Back to cases
          </Link>
        </div>
      </div>
    )
  }

  if (!dossier) return null

  const summary = dossier.summary
  const question = typeof summary.question === 'string' ? summary.question : dossier.case_file.latest_user_message
  const recommendation = typeof summary.recommendation === 'string' ? summary.recommendation : null
  const toolsUsed = Array.isArray(summary.tools_used) ? summary.tools_used.filter((item): item is string => typeof item === 'string') : []

  return (
    <div className="min-h-[calc(100dvh-3rem)] overflow-y-auto bg-[radial-gradient(circle_at_12%_0%,_rgba(16,185,129,0.15),_transparent_30%),radial-gradient(circle_at_90%_8%,_rgba(245,158,11,0.11),_transparent_30%),linear-gradient(180deg,_rgba(248,250,252,0.96),_rgba(255,255,255,0.98))] px-5 py-5 dark:bg-[radial-gradient(circle_at_12%_0%,_rgba(16,185,129,0.18),_transparent_30%),radial-gradient(circle_at_90%_8%,_rgba(245,158,11,0.10),_transparent_30%),linear-gradient(180deg,_rgba(2,6,23,0.98),_rgba(15,23,42,0.99))]">
      <div className="mx-auto max-w-7xl space-y-5">
        <header className="rounded-[1.8rem] border border-slate-200/80 bg-white/74 p-5 shadow-xl shadow-slate-900/[0.04] backdrop-blur-xl dark:border-slate-800/80 dark:bg-slate-950/58">
          <div className="flex flex-col gap-5 lg:flex-row lg:items-start lg:justify-between">
            <div className="min-w-0">
              <div className="mb-4 flex flex-wrap gap-2">
                <button
                  type="button"
                  onClick={() => navigate('/reevu/cases')}
                  className="inline-flex items-center gap-2 rounded-full border border-slate-200 bg-white/70 px-3 py-1.5 text-xs font-medium text-slate-600 transition hover:border-emerald-200 hover:text-emerald-700 dark:border-slate-800 dark:bg-slate-950/50 dark:text-slate-300"
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                  Case Files
                </button>
                <button
                  type="button"
                  onClick={() => void loadDossier()}
                  className="inline-flex items-center gap-2 rounded-full border border-slate-200 bg-white/70 px-3 py-1.5 text-xs font-medium text-slate-600 transition hover:border-emerald-200 hover:text-emerald-700 dark:border-slate-800 dark:bg-slate-950/50 dark:text-slate-300"
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                  Refresh
                </button>
              </div>
              <div className="flex items-start gap-3">
                <div className="flex h-12 w-12 shrink-0 items-center justify-center rounded-2xl bg-emerald-50 text-emerald-700 dark:bg-emerald-950/35 dark:text-emerald-300">
                  <ReevuLogo className="h-7 w-7" />
                </div>
                <div className="min-w-0">
                  <p className="text-[11px] font-semibold uppercase tracking-[0.26em] text-emerald-700 dark:text-emerald-300">
                    REEVU Case Dossier
                  </p>
                  <h1 className="mt-1 line-clamp-2 text-3xl font-semibold tracking-tight text-slate-950 dark:text-slate-50">
                    {dossier.case_file.title}
                  </h1>
                  <div className="mt-3 flex flex-wrap gap-2">
                    <Chip value={dossier.case_file.status} />
                    <span className="inline-flex items-center gap-1 rounded-full border border-slate-200 bg-slate-50 px-2.5 py-1 text-[11px] text-slate-500 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-400">
                      <Clock className="h-3 w-3" />
                      {formatDate(dossier.case_file.updated_at)}
                    </span>
                  </div>
                </div>
              </div>
            </div>
            <Link
              to={`/reevu?case=${encodeURIComponent(dossier.case_file.external_case_id)}`}
              className="inline-flex items-center justify-center gap-2 rounded-2xl bg-slate-950 px-4 py-3 text-sm font-semibold text-white shadow-lg shadow-slate-950/20 transition hover:-translate-y-0.5 hover:bg-emerald-700 dark:bg-emerald-500 dark:text-slate-950 dark:hover:bg-emerald-400"
            >
              <Sparkles className="h-4 w-4" />
              Resume in REEVU
            </Link>
          </div>
        </header>

        <section className="grid gap-3 sm:grid-cols-2 lg:grid-cols-5">
          <Metric label="Messages" value={dossier.messages.length} />
          <Metric label="Run events" value={dossier.run_events.length} />
          <Metric label="Artifacts" value={dossier.artifacts.length} />
          <Metric label="Approvals" value={dossier.approval_gates.length} />
          <Metric label="Executions" value={dossier.approval_execution_receipts.length} />
        </section>

        <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_420px]">
          <main className="space-y-5">
            <Section title="Question And Recommendation" eyebrow="Decision frame" icon={<Archive className="h-4 w-4" />}>
              <div className="grid gap-3 lg:grid-cols-2">
                <div className="rounded-2xl border border-slate-200/80 bg-slate-50/80 p-4 dark:border-slate-800 dark:bg-slate-900/50">
                  <p className="text-[10px] font-semibold uppercase tracking-[0.2em] text-slate-400 dark:text-slate-500">Question</p>
                  <p className="mt-2 text-sm leading-relaxed text-slate-700 dark:text-slate-200">{question || 'No user question captured.'}</p>
                </div>
                <div className="rounded-2xl border border-slate-200/80 bg-slate-50/80 p-4 dark:border-slate-800 dark:bg-slate-900/50">
                  <p className="text-[10px] font-semibold uppercase tracking-[0.2em] text-slate-400 dark:text-slate-500">Recommendation</p>
                  <p className="mt-2 text-sm leading-relaxed text-slate-700 dark:text-slate-200">{recommendation || 'No final recommendation artifact captured yet.'}</p>
                </div>
              </div>
              {toolsUsed.length > 0 && (
                <div className="mt-4 flex flex-wrap gap-1.5">
                  {toolsUsed.map(tool => <Chip key={tool} value={tool} />)}
                </div>
              )}
            </Section>

            <EvidenceSummary dossier={dossier} />

            <Section title="Run Timeline" eyebrow="ReevuRun journal" icon={<GitBranch className="h-4 w-4" />}>
              <div className="space-y-2">
                {dossier.run_events.length > 0 ? dossier.run_events.map(event => (
                  <article key={event.id} className="rounded-2xl border border-slate-200/80 bg-slate-50/80 p-4 dark:border-slate-800 dark:bg-slate-900/50">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div>
                        <h3 className="font-mono text-xs font-semibold text-slate-950 dark:text-slate-50">{event.event}</h3>
                        <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">{event.title || event.detail || event.tool_display_name || event.tool_name || 'Run event'}</p>
                      </div>
                      <Chip value={event.status} />
                    </div>
                    <div className="mt-3 flex flex-wrap gap-1.5">
                      {event.trust_state && <Chip value={event.trust_state} />}
                      {event.tool_display_name && <Chip value={event.tool_display_name} />}
                      {typeof event.records_touched === 'number' && <Chip value={`${event.records_touched} records`} />}
                    </div>
                  </article>
                )) : (
                  <p className="rounded-2xl border border-dashed border-slate-200 bg-slate-50 px-4 py-6 text-center text-sm text-slate-500 dark:border-slate-800 dark:bg-slate-900/45 dark:text-slate-400">
                    No first-class run events have been journaled yet.
                  </p>
                )}
              </div>
            </Section>

            <Section title="Conversation Excerpt" eyebrow="Case history" icon={<FileText className="h-4 w-4" />}>
              <div className="space-y-3">
                {dossier.messages.slice(-8).map(message => (
                  <article key={message.id} className={cn(
                    'rounded-2xl border p-4 text-sm leading-relaxed',
                    message.role === 'user'
                      ? 'border-emerald-200 bg-emerald-50/80 text-emerald-950 dark:border-emerald-900/70 dark:bg-emerald-950/25 dark:text-emerald-100'
                      : 'border-slate-200 bg-slate-50/80 text-slate-700 dark:border-slate-800 dark:bg-slate-900/50 dark:text-slate-200',
                  )}>
                    <div className="mb-2 flex items-center justify-between gap-2">
                      <Chip value={message.role} />
                      <span className="text-[10px] text-slate-400 dark:text-slate-500">{formatDate(message.occurred_at || message.created_at)}</span>
                    </div>
                    <p className="whitespace-pre-wrap">{message.content}</p>
                  </article>
                ))}
              </div>
            </Section>
          </main>

          <aside className="space-y-5">
            <Section title="Approvals" eyebrow="Execution control" icon={<ShieldCheck className="h-4 w-4" />}>
              <div className="space-y-3">
                {dossier.approval_gates.length > 0 ? dossier.approval_gates.map(gate => (
                  <article key={gate.id} className="rounded-2xl border border-amber-200/80 bg-amber-50/80 p-4 dark:border-amber-900/70 dark:bg-amber-950/20">
                    <div className="flex items-start justify-between gap-2">
                      <div>
                        <h3 className="text-sm font-semibold text-amber-950 dark:text-amber-100">{gate.title}</h3>
                        <p className="mt-1 text-xs leading-relaxed text-amber-800 dark:text-amber-200">{gate.reason}</p>
                      </div>
                      <Lock className="h-4 w-4 text-amber-600 dark:text-amber-300" />
                    </div>
                    <div className="mt-3 flex flex-wrap gap-1.5">
                      <Chip value={gate.status} />
                      <Chip value={gate.trust_state} />
                      {gate.tool_display_name && <Chip value={gate.tool_display_name} />}
                    </div>
                  </article>
                )) : (
                  <p className="rounded-2xl border border-dashed border-slate-200 bg-slate-50 px-4 py-5 text-center text-sm text-slate-500 dark:border-slate-800 dark:bg-slate-900/45 dark:text-slate-400">
                    No approval gates recorded.
                  </p>
                )}
                {dossier.approval_execution_receipts.map(receipt => (
                  <article key={receipt.id} className="rounded-2xl border border-slate-200/80 bg-white/80 p-3 text-xs dark:border-slate-800 dark:bg-slate-950/55">
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-semibold text-slate-800 dark:text-slate-100">{formatLabel(receipt.action)}</span>
                      <Chip value={receipt.execution_status} />
                    </div>
                    <p className="mt-1 text-slate-500 dark:text-slate-400">{receipt.rollback_strategy || 'No rollback strategy recorded.'}</p>
                  </article>
                ))}
              </div>
            </Section>

            <Section title="Artifacts" eyebrow="Ingestion pipeline" icon={<FileText className="h-4 w-4" />}>
              <input
                ref={uploadInputRef}
                type="file"
                className="sr-only"
                accept=".csv,.tsv,.pdf,.txt,.md,.json,.yaml,.yml"
                onChange={(event) => void handleCaseUpload(event.currentTarget.files)}
              />
              <button
                type="button"
                onClick={() => uploadInputRef.current?.click()}
                className="mb-3 inline-flex w-full items-center justify-center gap-2 rounded-2xl border border-dashed border-emerald-200 bg-emerald-50/70 px-4 py-3 text-xs font-semibold text-emerald-800 transition hover:bg-emerald-50 dark:border-emerald-900/70 dark:bg-emerald-950/25 dark:text-emerald-200"
              >
                <UploadCloud className="h-4 w-4" />
                {busyKey?.startsWith('upload:') ? 'Uploading artifact...' : 'Upload file into this case'}
              </button>
              <div className="space-y-3">
                {dossier.artifacts.length > 0 ? dossier.artifacts.map(artifact => (
                  <ArtifactCard
                    key={artifact.id}
                    artifact={artifact}
                    isIngested={ingestedArtifacts.has(artifact.artifact_id) || busyKey === `artifact:${artifact.artifact_id}`}
                    onIngest={handleArtifactIngest}
                  />
                )) : (
                  <p className="rounded-2xl border border-dashed border-slate-200 bg-slate-50 px-4 py-5 text-center text-sm text-slate-500 dark:border-slate-800 dark:bg-slate-900/45 dark:text-slate-400">
                    No scoped artifacts yet.
                  </p>
                )}
              </div>
            </Section>

            <Section title="Expert Lanes" eyebrow="Reasoning tracks" icon={<GitBranch className="h-4 w-4" />}>
              <div className="space-y-2">
                {dossier.expert_lanes.map(lane => (
                  <article key={lane.id} className="rounded-2xl border border-slate-200/80 bg-slate-50/80 p-3 dark:border-slate-800 dark:bg-slate-900/50">
                    <div className="flex items-center justify-between gap-2">
                      <h3 className="text-sm font-semibold text-slate-950 dark:text-slate-50">{lane.label}</h3>
                      <Chip value={lane.status} />
                    </div>
                    <p className="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">{lane.description || 'Reasoning lane captured from REEVU orchestration.'}</p>
                    <div className="mt-2 flex flex-wrap gap-1.5">
                      <Chip value={lane.trust_state} />
                      <Chip value={`${lane.evidence_count} records`} />
                    </div>
                  </article>
                ))}
              </div>
            </Section>

            <Section title="Playbooks" eyebrow="Executable workflows" icon={<Play className="h-4 w-4" />}>
              <div className="space-y-3">
                {playbooks.map(playbook => (
                  <article key={playbook.id} className="rounded-2xl border border-slate-200/80 bg-slate-50/80 p-4 dark:border-slate-800 dark:bg-slate-900/50">
                    <div className="flex items-start justify-between gap-3">
                      <div>
                        <h3 className="text-sm font-semibold text-slate-950 dark:text-slate-50">{playbook.title}</h3>
                        <p className="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">{playbook.description}</p>
                      </div>
                      <Chip value={playbook.trust_state} />
                    </div>
                    <button
                      type="button"
                      onClick={() => void handlePlaybookStart(playbook.id)}
                      disabled={busyKey === `playbook:${playbook.id}`}
                      className="mt-3 inline-flex items-center gap-1.5 rounded-full border border-emerald-200 bg-emerald-50 px-3 py-1.5 text-[11px] font-semibold text-emerald-800 transition hover:bg-emerald-100 disabled:cursor-wait disabled:opacity-70 dark:border-emerald-900/70 dark:bg-emerald-950/30 dark:text-emerald-200"
                    >
                      <Play className="h-3.5 w-3.5" />
                      {busyKey === `playbook:${playbook.id}` ? 'Planning...' : 'Start workflow'}
                    </button>
                  </article>
                ))}
                {dossier.playbook_runs.length > 0 && (
                  <div className="rounded-2xl border border-slate-200/80 bg-white/80 p-3 dark:border-slate-800 dark:bg-slate-950/55">
                    <p className="text-[10px] font-semibold uppercase tracking-[0.18em] text-slate-400 dark:text-slate-500">Runs</p>
                    <div className="mt-2 space-y-2">
                      {dossier.playbook_runs.map(run => (
                        <div key={run.id} className="flex items-center justify-between gap-2 text-xs">
                          <span className="font-medium text-slate-700 dark:text-slate-200">{run.title}</span>
                          <Chip value={run.status} />
                        </div>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            </Section>

            <Section title="Connector Registry" eyebrow="Backend authority" icon={<Database className="h-4 w-4" />}>
              <div className="space-y-3">
                {dossier.connector_tools.map(connector => (
                  <ConnectorCard key={connector.id} connector={connector} onReview={handleTrustReview} />
                ))}
              </div>
            </Section>

            {dossier.trust_reviews.length > 0 && (
              <Section title="Trust Reviews" eyebrow="Promotion workflow" icon={<Wrench className="h-4 w-4" />}>
                <div className="space-y-2">
                  {dossier.trust_reviews.map(review => (
                    <article key={review.id} className="rounded-2xl border border-slate-200/80 bg-slate-50/80 p-3 text-xs dark:border-slate-800 dark:bg-slate-900/50">
                      <div className="flex items-center justify-between gap-2">
                        <span className="font-semibold text-slate-900 dark:text-slate-100">{review.surface_name}</span>
                        <Chip value={review.status} />
                      </div>
                      <p className="mt-1 leading-relaxed text-slate-500 dark:text-slate-400">{review.audit_summary}</p>
                    </article>
                  ))}
                </div>
              </Section>
            )}
          </aside>
        </div>
      </div>
    </div>
  )
}

export default ReevuCaseDossier
