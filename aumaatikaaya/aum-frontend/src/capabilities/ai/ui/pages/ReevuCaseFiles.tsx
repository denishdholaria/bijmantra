import * as React from 'react'
import { Link, useNavigate } from 'react-router-dom'
import {
  Archive,
  ArrowLeft,
  BrainCircuit,
  Clock,
  FileText,
  Filter,
  GitBranch,
  Search,
  ShieldCheck,
  Sparkles,
} from 'lucide-react'

import { ReevuLogo } from '@/components/ai/ReevuTrigger'
import { listReevuCaseFiles, type ReevuCaseFileServer } from '@/lib/reevu-workbench-api'
import { cn } from '@/shared/lib/utils'
import { useAuthStore } from '@/platform/auth/auth'

const STATUS_OPTIONS = [
  { value: 'all', label: 'All cases' },
  { value: 'open', label: 'Open' },
  { value: 'requires_review', label: 'Review' },
  { value: 'completed', label: 'Completed' },
  { value: 'failed', label: 'Failed' },
]

const TRUST_OPTIONS = [
  { value: 'all', label: 'Any trust' },
  { value: 'trusted', label: 'Trusted' },
  { value: 'partial', label: 'Partial' },
  { value: 'requires_review', label: 'Review' },
  { value: 'missing_authority', label: 'Missing authority' },
]

function formatLabel(value: string): string {
  return value.replace(/[._-]/g, ' ').replace(/\b\w/g, character => character.toUpperCase())
}

function statusClasses(status: string): string {
  if (status === 'completed') return 'border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-900/70 dark:bg-emerald-950/30 dark:text-emerald-300'
  if (status === 'requires_review') return 'border-amber-200 bg-amber-50 text-amber-800 dark:border-amber-900/70 dark:bg-amber-950/30 dark:text-amber-200'
  if (status === 'failed') return 'border-rose-200 bg-rose-50 text-rose-700 dark:border-rose-900/70 dark:bg-rose-950/30 dark:text-rose-300'
  return 'border-sky-200 bg-sky-50 text-sky-700 dark:border-sky-900/70 dark:bg-sky-950/30 dark:text-sky-300'
}

function formatDate(value: string): string {
  return new Date(value).toLocaleString([], {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  })
}

function StatCard({
  icon,
  label,
  value,
}: {
  icon: React.ReactNode
  label: string
  value: string | number
}) {
  return (
    <div className="rounded-2xl border border-slate-200/80 bg-white/75 p-4 shadow-sm backdrop-blur dark:border-slate-800/80 dark:bg-slate-950/55">
      <div className="flex items-center gap-3">
        <div className="flex h-10 w-10 items-center justify-center rounded-xl border border-emerald-200/80 bg-emerald-50 text-emerald-700 dark:border-emerald-900/60 dark:bg-emerald-950/30 dark:text-emerald-300">
          {icon}
        </div>
        <div>
          <p className="text-[10px] font-semibold uppercase tracking-[0.18em] text-slate-400 dark:text-slate-500">{label}</p>
          <p className="mt-1 text-xl font-semibold text-slate-950 dark:text-slate-50">{value}</p>
        </div>
      </div>
    </div>
  )
}

function CaseCard({ caseFile }: { caseFile: ReevuCaseFileServer }) {
  const domains = caseFile.domains ?? []

  return (
    <Link
      to={`/reevu/cases/${encodeURIComponent(caseFile.external_case_id)}`}
      className="group block rounded-[1.35rem] border border-slate-200/80 bg-white/78 p-5 shadow-sm shadow-slate-900/[0.03] backdrop-blur transition hover:-translate-y-0.5 hover:border-emerald-200 hover:shadow-xl hover:shadow-emerald-900/10 dark:border-slate-800/80 dark:bg-slate-950/58 dark:hover:border-emerald-900/70"
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <span className={cn('rounded-full border px-2.5 py-1 text-[11px] font-semibold', statusClasses(caseFile.status))}>
              {formatLabel(caseFile.status)}
            </span>
            <span className="inline-flex items-center gap-1 text-[11px] text-slate-400 dark:text-slate-500">
              <Clock className="h-3 w-3" />
              {formatDate(caseFile.updated_at)}
            </span>
          </div>
          <h2 className="mt-3 line-clamp-2 text-lg font-semibold tracking-tight text-slate-950 transition-colors group-hover:text-emerald-800 dark:text-slate-50 dark:group-hover:text-emerald-200">
            {caseFile.title}
          </h2>
          {caseFile.latest_user_message && (
            <p className="mt-2 line-clamp-2 text-sm leading-relaxed text-slate-500 dark:text-slate-400">
              {caseFile.latest_user_message}
            </p>
          )}
        </div>
        <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-2xl border border-slate-200 bg-slate-50 text-slate-500 transition group-hover:border-emerald-200 group-hover:bg-emerald-50 group-hover:text-emerald-700 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-400 dark:group-hover:border-emerald-900/70 dark:group-hover:bg-emerald-950/30 dark:group-hover:text-emerald-300">
          <Archive className="h-5 w-5" />
        </div>
      </div>

      <div className="mt-4 grid grid-cols-2 gap-2 sm:grid-cols-5">
        <Metric label="Messages" value={caseFile.message_count} />
        <Metric label="Runs" value={caseFile.run_count} />
        <Metric label="Evidence" value={caseFile.evidence_snapshot_count} />
        <Metric label="Artifacts" value={caseFile.artifact_count} />
        <Metric label="Decisions" value={caseFile.decision_count} />
      </div>

      {domains.length > 0 && (
        <div className="mt-4 flex flex-wrap gap-1.5">
          {domains.slice(0, 6).map(domain => (
            <span key={domain} className="rounded-full border border-slate-200 bg-slate-50 px-2 py-0.5 text-[10px] font-medium text-slate-500 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-400">
              {formatLabel(domain)}
            </span>
          ))}
        </div>
      )}
    </Link>
  )
}

function Metric({ label, value }: { label: string; value: string | number }) {
  return (
    <div className="rounded-xl border border-slate-200/75 bg-slate-50/75 px-3 py-2 dark:border-slate-800 dark:bg-slate-900/50">
      <p className="text-[10px] font-semibold uppercase tracking-wide text-slate-400 dark:text-slate-500">{label}</p>
      <p className="mt-1 text-sm font-semibold text-slate-900 dark:text-slate-100">{value}</p>
    </div>
  )
}

export function ReevuCaseFiles() {
  const navigate = useNavigate()
  const token = useAuthStore(state => state.token)
  const [cases, setCases] = React.useState<ReevuCaseFileServer[]>([])
  const [search, setSearch] = React.useState('')
  const [status, setStatus] = React.useState('all')
  const [trustState, setTrustState] = React.useState('all')
  const [isLoading, setIsLoading] = React.useState(false)
  const [error, setError] = React.useState<string | null>(null)
  const deferredSearch = React.useDeferredValue(search)

  React.useEffect(() => {
    if (!token) {
      setError('Sign in to view REEVU case files.')
      return
    }

    const controller = new AbortController()
    setIsLoading(true)
    setError(null)
    void listReevuCaseFiles({
      token,
      search: deferredSearch,
      status,
      trustState,
      signal: controller.signal,
    })
      .then(setCases)
      .catch((err) => {
        if (controller.signal.aborted) return
        setError(err instanceof Error ? err.message : 'Unable to load REEVU cases.')
      })
      .finally(() => {
        if (!controller.signal.aborted) setIsLoading(false)
      })

    return () => controller.abort()
  }, [deferredSearch, status, token, trustState])

  const totals = React.useMemo(() => ({
    cases: cases.length,
    review: cases.filter(entry => entry.status === 'requires_review').length,
    artifacts: cases.reduce((sum, entry) => sum + entry.artifact_count, 0),
    runs: cases.reduce((sum, entry) => sum + entry.run_count, 0),
  }), [cases])

  return (
    <div className="min-h-[calc(100dvh-3rem)] overflow-y-auto bg-[radial-gradient(circle_at_8%_0%,_rgba(16,185,129,0.14),_transparent_30%),radial-gradient(circle_at_88%_12%,_rgba(245,158,11,0.12),_transparent_28%),linear-gradient(180deg,_rgba(248,250,252,0.96),_rgba(255,255,255,0.98))] px-5 py-5 dark:bg-[radial-gradient(circle_at_8%_0%,_rgba(16,185,129,0.18),_transparent_30%),radial-gradient(circle_at_88%_12%,_rgba(245,158,11,0.10),_transparent_28%),linear-gradient(180deg,_rgba(2,6,23,0.98),_rgba(15,23,42,0.99))]">
      <div className="mx-auto max-w-7xl space-y-5">
        <header className="rounded-[1.8rem] border border-slate-200/80 bg-white/72 p-5 shadow-xl shadow-slate-900/[0.04] backdrop-blur-xl dark:border-slate-800/80 dark:bg-slate-950/58">
          <div className="flex flex-col gap-5 lg:flex-row lg:items-end lg:justify-between">
            <div>
              <button
                type="button"
                onClick={() => navigate('/reevu')}
                className="mb-4 inline-flex items-center gap-2 rounded-full border border-slate-200 bg-white/70 px-3 py-1.5 text-xs font-medium text-slate-600 transition hover:border-emerald-200 hover:text-emerald-700 dark:border-slate-800 dark:bg-slate-950/50 dark:text-slate-300 dark:hover:border-emerald-900 dark:hover:text-emerald-300"
              >
                <ArrowLeft className="h-3.5 w-3.5" />
                Back to REEVU
              </button>
              <div className="flex items-center gap-3">
                <div className="flex h-12 w-12 items-center justify-center rounded-2xl bg-emerald-50 text-emerald-700 dark:bg-emerald-950/35 dark:text-emerald-300">
                  <ReevuLogo className="h-7 w-7" />
                </div>
                <div>
                  <p className="text-[11px] font-semibold uppercase tracking-[0.26em] text-emerald-700 dark:text-emerald-300">
                    REEVU Case Files
                  </p>
                  <h1 className="mt-1 text-3xl font-semibold tracking-tight text-slate-950 dark:text-slate-50">
                    Advisory memory for serious decisions
                  </h1>
                </div>
              </div>
              <p className="mt-4 max-w-3xl text-sm leading-relaxed text-slate-600 dark:text-slate-300">
                Reopen, resume, search, and review past agricultural advisory cases with evidence, runs, artifacts, approvals, and final decisions preserved as a durable dossier.
              </p>
            </div>
            <Link
              to="/reevu"
              className="inline-flex items-center justify-center gap-2 rounded-2xl bg-slate-950 px-4 py-3 text-sm font-semibold text-white shadow-lg shadow-slate-950/20 transition hover:-translate-y-0.5 hover:bg-emerald-700 dark:bg-emerald-500 dark:text-slate-950 dark:hover:bg-emerald-400"
            >
              <Sparkles className="h-4 w-4" />
              New REEVU Run
            </Link>
          </div>
        </header>

        <section className="grid gap-3 md:grid-cols-4">
          <StatCard icon={<Archive className="h-5 w-5" />} label="Cases" value={totals.cases} />
          <StatCard icon={<ShieldCheck className="h-5 w-5" />} label="Needs Review" value={totals.review} />
          <StatCard icon={<FileText className="h-5 w-5" />} label="Artifacts" value={totals.artifacts} />
          <StatCard icon={<GitBranch className="h-5 w-5" />} label="Runs" value={totals.runs} />
        </section>

        <section className="rounded-[1.35rem] border border-slate-200/80 bg-white/72 p-4 shadow-sm backdrop-blur dark:border-slate-800/80 dark:bg-slate-950/55">
          <div className="grid gap-3 lg:grid-cols-[minmax(0,1fr)_180px_210px]">
            <label className="relative">
              <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
              <input
                value={search}
                onChange={(event) => setSearch(event.target.value)}
                placeholder="Search case question, title, or recent context..."
                className="h-11 w-full rounded-2xl border border-slate-200 bg-white/80 pl-9 pr-3 text-sm outline-none transition focus:border-emerald-300 focus:ring-2 focus:ring-emerald-100 dark:border-slate-800 dark:bg-slate-950/70 dark:text-slate-100 dark:focus:border-emerald-800 dark:focus:ring-emerald-950"
              />
            </label>
            <label className="relative">
              <Filter className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
              <select
                value={status}
                onChange={(event) => setStatus(event.target.value)}
                className="h-11 w-full appearance-none rounded-2xl border border-slate-200 bg-white/80 pl-9 pr-3 text-sm outline-none transition focus:border-emerald-300 focus:ring-2 focus:ring-emerald-100 dark:border-slate-800 dark:bg-slate-950/70 dark:text-slate-100"
              >
                {STATUS_OPTIONS.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}
              </select>
            </label>
            <select
              value={trustState}
              onChange={(event) => setTrustState(event.target.value)}
              className="h-11 w-full rounded-2xl border border-slate-200 bg-white/80 px-3 text-sm outline-none transition focus:border-emerald-300 focus:ring-2 focus:ring-emerald-100 dark:border-slate-800 dark:bg-slate-950/70 dark:text-slate-100"
            >
              {TRUST_OPTIONS.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}
            </select>
          </div>
        </section>

        {error && (
          <div className="rounded-2xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-700 dark:border-rose-900/70 dark:bg-rose-950/30 dark:text-rose-200">
            {error}
          </div>
        )}

        <section className="grid gap-3">
          {isLoading ? (
            <div className="rounded-[1.35rem] border border-slate-200/80 bg-white/70 p-8 text-center text-sm text-slate-500 dark:border-slate-800 dark:bg-slate-950/55 dark:text-slate-400">
              Loading REEVU case files...
            </div>
          ) : cases.length > 0 ? (
            cases.map(caseFile => <CaseCard key={caseFile.external_case_id} caseFile={caseFile} />)
          ) : (
            <div className="rounded-[1.35rem] border border-dashed border-slate-300 bg-white/65 p-10 text-center dark:border-slate-800 dark:bg-slate-950/45">
              <BrainCircuit className="mx-auto h-10 w-10 text-slate-300 dark:text-slate-700" />
              <h2 className="mt-3 text-lg font-semibold text-slate-900 dark:text-slate-100">No case files yet</h2>
              <p className="mx-auto mt-2 max-w-md text-sm leading-relaxed text-slate-500 dark:text-slate-400">
                Start a REEVU run, ask a substantial advisory question, or attach context. The workbench will preserve the case trail here.
              </p>
            </div>
          )}
        </section>
      </div>
    </div>
  )
}

export default ReevuCaseFiles
