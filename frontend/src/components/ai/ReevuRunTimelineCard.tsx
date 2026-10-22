import { useMemo, useState } from 'react'
import { Activity, AlertTriangle, CheckCircle2, Circle, Loader2, ShieldCheck } from 'lucide-react'

import type { ReevuRunEvent } from '@/lib/reevu-chat-stream'
import { cn } from '@/shared/lib/utils'

interface ReevuRunTimelineCardProps {
  events?: ReevuRunEvent[]
}

type TraceKind = 'run' | 'tool' | 'evidence' | 'approval' | 'guardrail'

function formatLabel(value: string): string {
  return value
    .replace(/\./g, ' ')
    .replace(/_/g, ' ')
    .replace(/\b\w/g, character => character.toUpperCase())
}

function statusClasses(status: string): string {
  const normalized = status.trim().toLowerCase()

  if (normalized === 'completed') {
    return 'border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-900/70 dark:bg-emerald-950/30 dark:text-emerald-300'
  }

  if (normalized === 'failed' || normalized === 'safe_failure') {
    return 'border-amber-200 bg-amber-50 text-amber-800 dark:border-amber-900/70 dark:bg-amber-950/30 dark:text-amber-200'
  }

  if (normalized === 'required') {
    return 'border-amber-200 bg-amber-50 text-amber-800 dark:border-amber-900/70 dark:bg-amber-950/30 dark:text-amber-200'
  }

  return 'border-slate-200 bg-slate-50 text-slate-600 dark:border-slate-800 dark:bg-slate-900/60 dark:text-slate-300'
}

function kindClasses(kind: TraceKind): string {
  switch (kind) {
    case 'tool':
      return 'border-sky-200 bg-sky-50 text-sky-700 dark:border-sky-900/70 dark:bg-sky-950/30 dark:text-sky-300'
    case 'evidence':
      return 'border-violet-200 bg-violet-50 text-violet-700 dark:border-violet-900/70 dark:bg-violet-950/30 dark:text-violet-300'
    case 'approval':
      return 'border-amber-200 bg-amber-50 text-amber-800 dark:border-amber-900/70 dark:bg-amber-950/30 dark:text-amber-200'
    case 'guardrail':
      return 'border-red-200 bg-red-50 text-red-700 dark:border-red-900/70 dark:bg-red-950/30 dark:text-red-300'
    default:
      return 'border-slate-200 bg-white text-slate-500 dark:border-slate-800 dark:bg-slate-950 dark:text-slate-400'
  }
}

function traceKind(event: ReevuRunEvent): TraceKind {
  if (event.safe_failure) return 'guardrail'
  if (event.approval_required || event.approval_id) return 'approval'
  if (event.tool_name || event.function_call) return 'tool'
  if (
    event.evidence_count !== undefined ||
    event.calculation_count !== undefined ||
    (event.domains_involved && event.domains_involved.length > 0)
  ) {
    return 'evidence'
  }
  return 'run'
}

function isInFlight(event: ReevuRunEvent): boolean {
  const normalized = event.status.trim().toLowerCase()
  return normalized === 'started' || normalized === 'in_progress'
}

function EventIcon({ status }: { status: string }) {
  const normalized = status.trim().toLowerCase()

  if (normalized === 'completed') {
    return <CheckCircle2 className="h-3.5 w-3.5" />
  }

  if (normalized === 'failed' || normalized === 'safe_failure') {
    return <AlertTriangle className="h-3.5 w-3.5" />
  }

  if (normalized === 'started' || normalized === 'in_progress') {
    return <Loader2 className="h-3.5 w-3.5 animate-spin" />
  }

  if (normalized === 'required') {
    return <ShieldCheck className="h-3.5 w-3.5" />
  }

  return <Circle className="h-3.5 w-3.5" />
}

function statusLabel(status: string): string {
  const normalized = status.trim().toLowerCase()
  // Q2: ACP WaitingForConfirmation language — "required" is a request state,
  // not a settled outcome.
  if (normalized === 'required') return 'Waiting for confirmation'
  return formatLabel(status)
}

function outcomeTitle(display: ReevuRunEvent): string {
  // Q1: outcome language — backend titles are generic ("Domain tool completed");
  // rewrite from recorded counts so the ledger reads as results, not mechanics.
  const tool = display.tool_name ?? display.function_call ?? null
  const evidence = typeof display.evidence_count === 'number' ? display.evidence_count : null
  const records = typeof display.records_touched === 'number' ? display.records_touched : null
  const calcs = typeof display.calculation_count === 'number' ? display.calculation_count : null
  const gaps = display.missing_evidence_signals?.length ?? 0
  const base = lifecycleBase(display.event)

  if (base === 'tool' && tool) {
    const parts: string[] = [tool]
    if (evidence !== null) parts.push(`${evidence} records`)
    else if (records !== null) parts.push(`${records} records`)
    if (calcs !== null) parts.push(`${calcs} calcs`)
    if (parts.length > 1) return parts.join(' · ')
  }
  if (display.event === 'evidence.updated' && evidence !== null) {
    return `Evidence packet attached · ${evidence} refs`
  }
  if (display.event === 'validation.completed' && gaps > 0) {
    return `Evidence validation complete · ${gaps} gaps`
  }
  if (display.event === 'approval.requested') {
    return display.title || 'Human approval gate'
  }
  return display.title || formatLabel(display.event)
}

function eventMeta(event: ReevuRunEvent): string[] {
  const meta: string[] = []

  if (event.tool_name) {
    meta.push(event.tool_name)
  }

  if (event.domains_involved?.length) {
    meta.push(event.domains_involved.join(', '))
  }

  if (typeof event.evidence_count === 'number') {
    meta.push(`${event.evidence_count} evidence refs`)
  }

  if (typeof event.calculation_count === 'number') {
    meta.push(`${event.calculation_count} calculations`)
  }

  if (event.missing_evidence_signals?.length) {
    meta.push(`${event.missing_evidence_signals.length} evidence gaps`)
  }

  return meta
}

function formatDuration(durationMs: unknown): string | null {
  if (typeof durationMs !== 'number' || !Number.isFinite(durationMs) || durationMs < 0) {
    return null
  }
  if (durationMs < 1000) return `${Math.round(durationMs)}ms`
  return `${(durationMs / 1000).toFixed(1)}s`
}

function formatClock(ts: unknown): string | null {
  if (typeof ts !== 'string' || !ts) return null
  const date = new Date(ts)
  if (Number.isNaN(date.getTime())) return null
  return date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })
}

function lifecycleBase(eventName: string): string {
  const dot = eventName.lastIndexOf('.')
  return dot === -1 ? eventName : eventName.slice(0, dot)
}

function isTerminalStatus(status: string): boolean {
  const normalized = status.trim().toLowerCase()
  // M18 DAG states: skipped is terminal (praxis chain executor Skipped).
  return normalized === 'completed' || normalized === 'failed' || normalized === 'safe_failure' || normalized === 'skipped'
}

export interface TraceRecord {
  key: string
  index: number
  kind: TraceKind
  /** Terminal event when a started/completed pair joined, else the single event. */
  display: ReevuRunEvent
  started?: ReevuRunEvent
  paired: boolean
}

/**
 * Join backend point-announcements into lifecycle records. The stream emits
 * `validation.started` and `validation.completed` as separate rows; without
 * pairing, every started row spins forever even in successful runs. A terminal
 * event closes the most recent open started event of the same base
 * (`validation`, `plan`, `tool`, …); anything else stands alone.
 */
export function pairRunEvents(runEvents: ReevuRunEvent[]): TraceRecord[] {
  const records: TraceRecord[] = []
  const openByBase = new Map<string, number>()

  runEvents.forEach((event, position) => {
    const base = lifecycleBase(event.event)
    const index = position + 1
    if (isTerminalStatus(event.status)) {
      const openPosition = openByBase.get(base)
      if (openPosition !== undefined) {
        const record = records[openPosition]
        const started = record.display
        record.display = { ...started, ...event }
        record.started = started
        record.paired = true
        record.key = `${event.run_id ?? 'run'}-${base}-lifecycle-${event.ts ?? index}`
        record.kind = traceKind(record.display)
        openByBase.delete(base)
        return
      }
    }
    if (isInFlight(event)) {
      // A second started event for the same base (e.g. next tool call) leaves
      // the previous one open: the backend never closed it, so it stays
      // honestly in-flight rather than being silently merged.
      openByBase.set(base, records.length)
    }
    const key = `${event.run_id ?? 'run'}-${event.event}-${event.status}-${event.ts ?? index}`
    records.push({ key, index, kind: traceKind(event), display: event, paired: false })
  })

  return records
}

export function ReevuRunTimelineCard({ events }: ReevuRunTimelineCardProps) {
  const [expanded, setExpanded] = useState(false)
  const [searchQuery, setSearchQuery] = useState('')
  const [actualDuration, setActualDuration] = useState(true)
  const [selectedKey, setSelectedKey] = useState<string | null>(null)
  const runEvents = events ?? []
  const latestEvent = runEvents[runEvents.length - 1]
  const records = useMemo(() => pairRunEvents(runEvents), [runEvents])
  const baseVisible = useMemo(
    () => (expanded ? records : records.slice(-5)),
    [expanded, records],
  )

  const indexed = baseVisible

  const filtered = useMemo(() => {
    const query = searchQuery.trim().toLowerCase()
    if (!query) return indexed
    return indexed.filter(({ display }) =>
      [
        display.title ?? '',
        display.event,
        display.detail ?? '',
        display.tool_name ?? '',
        (display.domains_involved ?? []).join(' '),
      ]
        .join(' ')
        .toLowerCase()
        .includes(query),
    )
  }, [indexed, searchQuery])

  const maxDuration = useMemo(
    () =>
      runEvents.reduce<number>(
        (max, event) => (typeof event.duration_ms === 'number' && event.duration_ms > max ? event.duration_ms : max),
        0,
      ),
    [runEvents],
  )

  const selected = useMemo(
    () => filtered.find(entry => entry.key === selectedKey) ?? null,
    [filtered, selectedKey],
  )

  // M17: session summary hover — model, evidence, duration in one title.
  const hoverSummary = useMemo(() => {
    let tools = 0
    let evidence = 0
    let approvals = 0
    let totalMs = 0
    for (const record of records) {
      if (record.kind === 'tool') tools += 1
      if (record.kind === 'approval') approvals += 1
      if (typeof record.display.evidence_count === 'number') evidence += record.display.evidence_count
      if (typeof record.display.duration_ms === 'number') totalMs += record.display.duration_ms
    }
    const parts = [`${records.length} records`]
    if (tools > 0) parts.push(`${tools} tools`)
    if (evidence > 0) parts.push(`${evidence} evidence`)
    if (approvals > 0) parts.push(`${approvals} approvals`)
    if (totalMs > 0) parts.push(totalMs < 1000 ? `${Math.round(totalMs)}ms` : `${(totalMs / 1000).toFixed(1)}s`)
    return parts.join(' · ')
  }, [records])

  // Q10: retry index — same tool failing repeatedly in one run gets
  // "retry n/2" so a loop reads as a loop, not N identical rows.
  const retryByKey = useMemo(() => {
    const failuresByTool = new Map<string, number>()
    const map = new Map<string, number>()
    for (const record of records) {
      const tool = record.display.tool_name ?? record.display.function_call ?? null
      const failed = record.display.status.trim().toLowerCase() === 'failed'
      if (tool && failed) {
        const count = (failuresByTool.get(tool) ?? 0) + 1
        failuresByTool.set(tool, count)
        if (count > 1) map.set(record.key, count)
      }
    }
    return map
  }, [records])

  if (runEvents.length === 0 || !latestEvent) {
    return null
  }

  return (
    <div className="mb-3 overflow-hidden rounded-2xl border border-emerald-200/70 bg-gradient-to-br from-emerald-50/90 via-white to-slate-50 shadow-sm dark:border-emerald-900/50 dark:from-emerald-950/20 dark:via-slate-950 dark:to-slate-900/70">
      <button
        type="button"
        onClick={() => setExpanded(previous => !previous)}
        className="flex w-full flex-wrap items-center justify-between gap-3 px-4 py-3 text-left"
        aria-label="Toggle REEVU run timeline"
        title={hoverSummary}
      >
        <div className="flex min-w-0 items-center gap-3">
          <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-emerald-600 text-white shadow-sm shadow-emerald-900/15">
            <Activity className="h-4 w-4" />
          </div>
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <p className="text-xs font-semibold uppercase tracking-[0.22em] text-emerald-700 dark:text-emerald-300">
                ReevuRun
              </p>
              <span className={cn(
                'rounded-full border px-2 py-0.5 text-[10px] font-medium',
                statusClasses(latestEvent.status),
              )}>
                {statusLabel(latestEvent.status)}
              </span>
            </div>
            <p className="mt-1 truncate text-sm font-medium text-slate-900 dark:text-slate-100">
              {outcomeTitle(latestEvent)}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2 text-[11px] text-slate-500 dark:text-slate-400">
          <span className="rounded-full border border-slate-200 bg-white/70 px-2 py-1 dark:border-slate-800 dark:bg-slate-950/60">
            {records.length} records
          </span>
          <span className="rounded-full border border-emerald-200 bg-white/70 px-2 py-1 text-emerald-700 dark:border-emerald-900 dark:bg-slate-950/60 dark:text-emerald-300">
            {expanded ? 'Collapse' : 'Inspect'}
          </span>
        </div>
      </button>

      {expanded && (
        <div className="flex flex-wrap items-center gap-2 border-t border-emerald-100/80 px-4 py-2 dark:border-emerald-950/80" role="toolbar" aria-label="Trace ledger controls">
          <input
            type="search"
            value={searchQuery}
            onChange={event => setSearchQuery(event.currentTarget.value)}
            placeholder="Filter trace…"
            aria-label="Filter trace events"
            className="h-7 min-w-40 flex-1 rounded-full border border-slate-200 bg-white px-3 text-xs text-slate-700 outline-none placeholder:text-slate-400 focus:border-emerald-300 dark:border-slate-800 dark:bg-slate-950 dark:text-slate-200"
          />
          <button
            type="button"
            onClick={() => setActualDuration(previous => !previous)}
            aria-pressed={actualDuration}
            title={actualDuration ? 'Show equal-width timing' : 'Show recorded durations'}
            className="rounded-full border border-slate-200 bg-white/70 px-2.5 py-1 text-[11px] text-slate-600 dark:border-slate-800 dark:bg-slate-950/60 dark:text-slate-300"
          >
            {actualDuration ? 'Duration: actual' : 'Duration: equal'}
          </button>
        </div>
      )}

      {expanded && filtered.length > 1 && (
        <div className="flex items-center gap-1 border-t border-emerald-100/80 px-4 py-2 dark:border-emerald-950/80" role="img" aria-label="Trace minimap">
          {filtered.map(({ key, kind }) => (
            <button
              key={`mini-${key}`}
              type="button"
              onClick={() => setSelectedKey(previous => (previous === key ? null : key))}
              title={`Jump to record`}
              aria-label={`Jump to trace record`}
              className={cn(
                'h-3 min-w-2 flex-1 rounded-sm transition-opacity hover:opacity-100',
                selectedKey === key ? 'opacity-100' : 'opacity-60',
                kind === 'tool' ? 'bg-sky-400' : kind === 'evidence' ? 'bg-violet-400' : kind === 'approval' ? 'bg-amber-400' : kind === 'guardrail' ? 'bg-red-400' : 'bg-slate-300 dark:bg-slate-600',
              )}
            />
          ))}
        </div>
      )}

      <ol className="border-t border-emerald-100/80 px-4 py-3 dark:border-emerald-950/80">
        {filtered.map(({ display: event, key, index, kind, paired, started }, position) => {
          const meta = eventMeta(event)
          const durationLabel = formatDuration(event.duration_ms)
          const clockLabel = formatClock(event.ts)
          // Q3: elapsed • clock footer — never invent time, show what was recorded.
          const footerLabel = durationLabel && clockLabel
            ? `${durationLabel} • ${clockLabel}`
            : (durationLabel ?? (clockLabel ? `at ${clockLabel}` : null))
          const inFlight = isInFlight(event) && !durationLabel
          const isSelected = selectedKey === key
          const retryCount = retryByKey.get(key)
          // Q11: truncation honesty — long details collapse with an explicit flag.
          const isTruncated = typeof event.detail === 'string' && event.detail.length > 300
          const visibleDetail = isTruncated && !isSelected && typeof event.detail === 'string'
            ? `${event.detail.slice(0, 300)}…`
            : event.detail
          const barWidth = actualDuration && maxDuration > 0 && durationLabel
            ? `${Math.max(6, Math.round(((event.duration_ms as number) / maxDuration) * 100))}%`
            : null

          return (
            <li key={key} className="relative grid grid-cols-[1.25rem_1fr] gap-3 pb-3 last:pb-0">
              {position < filtered.length - 1 && (
                <span className="absolute left-[0.42rem] top-5 h-[calc(100%-1rem)] w-px bg-emerald-200/80 dark:bg-emerald-900/80" />
              )}
              <span className={cn(
                'z-10 mt-0.5 flex h-5 w-5 items-center justify-center rounded-full border bg-white dark:bg-slate-950',
                statusClasses(event.status),
              )}>
                <EventIcon status={event.status} />
              </span>
              <div className="min-w-0">
                <button
                  type="button"
                  onClick={() => setSelectedKey(previous => (previous === key ? null : key))}
                  aria-expanded={isSelected}
                  aria-label={`Inspect trace record ${index}`}
                  className={cn(
                    'w-full rounded-xl border px-2.5 py-2 text-left transition-colors',
                    isSelected
                      ? 'border-emerald-300 bg-emerald-50/70 dark:border-emerald-800 dark:bg-emerald-950/30'
                      : 'border-transparent hover:border-slate-200 hover:bg-white/60 dark:hover:border-slate-800 dark:hover:bg-slate-950/40',
                  )}
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-mono text-[10px] text-slate-400 dark:text-slate-500">#{index}</span>
                    <span className={cn('rounded-full border px-1.5 py-px text-[10px] font-medium', kindClasses(kind))}>
                      {kind}
                    </span>
                    {retryCount !== undefined && (
                      <span className="rounded-full border border-red-200 bg-red-50 px-1.5 py-px text-[10px] font-medium text-red-700 dark:border-red-900/70 dark:bg-red-950/30 dark:text-red-300" title="Same tool failed repeatedly in this run">
                        retry {retryCount - 1}/2
                      </span>
                    )}
                    {isTruncated && (
                      <span className="rounded-full border border-slate-200 px-1.5 py-px text-[10px] text-slate-500 dark:border-slate-800 dark:text-slate-400" title="Detail truncated in the ledger; inspect for the full text">
                        truncated
                      </span>
                    )}
                    <p className="min-w-0 flex-1 truncate text-sm font-medium text-slate-900 dark:text-slate-100">
                      {outcomeTitle(event)}
                    </p>
                    <span className="text-[10px] uppercase tracking-wide text-slate-400 dark:text-slate-500">
                      {formatLabel(event.event)}
                    </span>
                  </div>
                  {visibleDetail && (
                    <p className="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">
                      {visibleDetail}
                    </p>
                  )}
                  <div className="mt-1.5 flex items-center gap-2">
                    <span className="h-1 min-w-16 flex-1 overflow-hidden rounded-full bg-slate-100 dark:bg-slate-800" aria-hidden="true">
                      {barWidth ? (
                        <span className="block h-full rounded-full bg-emerald-500/70" style={{ width: barWidth }} />
                      ) : (
                        <span className={cn('block h-full w-2 rounded-full', inFlight ? 'animate-pulse bg-amber-400' : 'bg-slate-300 dark:bg-slate-600')} />
                      )}
                    </span>
                    <span className="text-[10px] tabular-nums text-slate-400 dark:text-slate-500">
                      {footerLabel ?? (inFlight ? 'running…' : '—')}
                    </span>
                  </div>
                  {meta.length > 0 && (
                    <div className="mt-2 flex flex-wrap gap-1.5">
                      {meta.map(item => (
                        <span
                          key={`${key}-${item}`}
                          className="rounded-full border border-slate-200 bg-white/70 px-2 py-0.5 text-[10px] text-slate-600 dark:border-slate-800 dark:bg-slate-950/60 dark:text-slate-300"
                        >
                          {item}
                        </span>
                      ))}
                    </div>
                  )}
                </button>
                {isSelected && selected && (
                  <div className="mt-2 rounded-xl border border-slate-200 bg-white/80 px-3 py-2 text-xs text-slate-600 dark:border-slate-800 dark:bg-slate-950/60 dark:text-slate-300">
                    <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
                      <dt className="text-slate-400">Status</dt>
                      <dd>{statusLabel(event.status)}</dd>
                      {event.tool_name && (<><dt className="text-slate-400">Tool</dt><dd className="font-mono">{event.tool_name}</dd></>)}
                      {event.function_call && (
                        <><dt className="text-slate-400">Call</dt><dd>
                          <details>
                            <summary className="cursor-pointer font-mono text-[11px]">show call</summary>
                            <pre className="mt-1 overflow-x-auto whitespace-pre-wrap break-words font-mono text-[11px]">{event.function_call}</pre>
                          </details>
                        </dd></>
                      )}
                      {event.domains_involved?.length ? (<><dt className="text-slate-400">Domains</dt><dd>{event.domains_involved.join(', ')}</dd></>) : null}
                      {typeof event.records_touched === 'number' && (<><dt className="text-slate-400">Records</dt><dd>{event.records_touched}</dd></>)}
                      {event.ts && (<><dt className="text-slate-400">At</dt><dd className="font-mono">{event.ts}</dd></>)}
                      {event.run_id && (<><dt className="text-slate-400">Run</dt><dd className="font-mono">{event.run_id}</dd></>)}
                      {event.case_id && (<><dt className="text-slate-400">Case</dt><dd className="font-mono">{event.case_id}</dd></>)}
                      {event.error && (<><dt className="text-slate-400">Error</dt><dd>{event.error}</dd></>)}
                      {event.safe_failure && (<><dt className="text-slate-400">Guardrail</dt><dd>{event.safe_failure.error_category.replace(/_/g, ' ')}</dd></>)}
                      {event.status.trim().toLowerCase() === 'required' && event.ts && (
                        <><dt className="text-slate-400">Awaiting since</dt><dd className="font-mono">{formatClock(event.ts) ?? event.ts}</dd></>
                      )}
                      {paired && started && (<><dt className="text-slate-400">Lifecycle</dt><dd>{formatLabel(started.event)} → {formatLabel(event.event)}</dd></>)}
                      {(event.approval_id || event.approval_status) && (
                        <><dt className="text-slate-400">Approval</dt><dd>{[event.approval_id, event.approval_status].filter(Boolean).join(' · ')}</dd></>
                      )}
                    </dl>
                  </div>
                )}
              </div>
            </li>
          )
        })}
      </ol>

      {expanded && filtered.length === 0 && (
        <div className="border-t border-emerald-100/80 px-4 py-3 text-center text-xs text-slate-500 dark:border-emerald-950/80 dark:text-slate-400">
          No trace records match this filter.
        </div>
      )}

      {!expanded && records.length > baseVisible.length && (
        <div className="border-t border-emerald-100/80 px-4 py-2 text-center text-[11px] text-slate-500 dark:border-emerald-950/80 dark:text-slate-400">
          Showing latest {baseVisible.length} of {records.length} trace records
        </div>
      )}

      {latestEvent.safe_failure && (
        <div className="border-t border-amber-100 bg-amber-50/70 px-4 py-2 text-xs text-amber-800 dark:border-amber-900/70 dark:bg-amber-950/20 dark:text-amber-200">
          <ShieldCheck className="mr-1 inline h-3.5 w-3.5" />
          Safe-failure guardrail active: {latestEvent.safe_failure.error_category.replace(/_/g, ' ')}
        </div>
      )}
    </div>
  )
}

export default ReevuRunTimelineCard
