import { Command, Play, ShieldCheck, UploadCloud, X } from 'lucide-react'

import type {
  ReevuApprovalGate,
  ReevuArtifact,
} from '@/lib/reevu-workbench'
import type { ReevuApprovalDecisionAction } from '@/lib/reevu-workbench-api'
import { cn } from '@/shared/lib/utils'

function formatWorkbenchLabel(value: string): string {
  return value.replace(/[._-]/g, ' ').replace(/\b\w/g, character => character.toUpperCase())
}

function workbenchChipClasses(value: string): string {
  const normalized = value.toLowerCase()
  if (
    normalized.includes('trusted')
    || normalized.includes('approved')
    || normalized.includes('reviewed')
    || normalized.includes('queued')
  ) {
    return 'border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-900/70 dark:bg-emerald-950/30 dark:text-emerald-300'
  }
  if (normalized.includes('partial') || normalized.includes('open') || normalized.includes('planned')) {
    return 'border-sky-200 bg-sky-50 text-sky-700 dark:border-sky-900/70 dark:bg-sky-950/30 dark:text-sky-300'
  }
  if (
    normalized.includes('review')
    || normalized.includes('pending')
    || normalized.includes('required')
    || normalized.includes('blocked')
  ) {
    return 'border-amber-200 bg-amber-50 text-amber-800 dark:border-amber-900/70 dark:bg-amber-950/30 dark:text-amber-200'
  }
  if (normalized.includes('failed') || normalized.includes('rejected') || normalized.includes('missing')) {
    return 'border-rose-200 bg-rose-50 text-rose-700 dark:border-rose-900/70 dark:bg-rose-950/30 dark:text-rose-300'
  }
  return 'border-slate-200 bg-slate-50 text-slate-700 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300'
}

function WorkbenchChip({ value }: { value: string }) {
  return (
    <span className={cn('rounded-full border px-2 py-0.5 text-[10px] font-semibold', workbenchChipClasses(value))}>
      {formatWorkbenchLabel(value)}
    </span>
  )
}

export function ReevuCommandPalette({
  isOpen,
  commands,
  onClose,
}: {
  isOpen: boolean
  commands: Array<{ label: string; detail: string; action: () => void }>
  onClose: () => void
}) {
  if (!isOpen) return null

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-slate-950/35 px-4 pt-[12vh] backdrop-blur-sm"
      onMouseDown={onClose}
    >
      <div
        className="w-full max-w-xl overflow-hidden rounded-[1.35rem] border border-slate-200 bg-white shadow-2xl shadow-slate-950/20 dark:border-slate-800 dark:bg-slate-950"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-slate-100 px-4 py-3 dark:border-slate-800">
          <div className="flex items-center gap-2">
            <Command className="h-4 w-4 text-emerald-600 dark:text-emerald-300" />
            <div>
              <p className="text-sm font-semibold text-slate-950 dark:text-slate-50">REEVU Command Palette</p>
              <p className="text-[11px] text-slate-400 dark:text-slate-500">
                Navigate, prime workflows, and open control surfaces.
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-full p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        <div className="max-h-[60vh] overflow-y-auto p-2">
          {commands.map(command => (
            <button
              key={command.label}
              type="button"
              onClick={() => {
                command.action()
                onClose()
              }}
              className="group flex w-full items-start gap-3 rounded-2xl px-3 py-3 text-left transition hover:bg-emerald-50 dark:hover:bg-emerald-950/25"
            >
              <div className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-xl border border-slate-200 bg-white text-slate-400 group-hover:border-emerald-200 group-hover:text-emerald-700 dark:border-slate-800 dark:bg-slate-900 dark:group-hover:border-emerald-900 dark:group-hover:text-emerald-300">
                <Play className="h-3.5 w-3.5" />
              </div>
              <div>
                <p className="text-sm font-semibold text-slate-900 dark:text-slate-100">{command.label}</p>
                <p className="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">{command.detail}</p>
              </div>
            </button>
          ))}
        </div>
      </div>
    </div>
  )
}

export function ReevuArtifactDrawer({
  isOpen,
  artifacts,
  busyKey,
  onClose,
  onIngest,
  onOpenCases,
}: {
  isOpen: boolean
  artifacts: ReevuArtifact[]
  busyKey: string | null
  onClose: () => void
  onIngest: (artifact: ReevuArtifact) => void
  onOpenCases: () => void
}) {
  if (!isOpen) return null

  return (
    <div className="fixed inset-0 z-40 bg-slate-950/25 backdrop-blur-sm" onMouseDown={onClose}>
      <aside
        className="ml-auto flex h-full w-full max-w-md flex-col border-l border-slate-200 bg-white shadow-2xl shadow-slate-950/20 dark:border-slate-800 dark:bg-slate-950"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <div className="flex items-start justify-between gap-3 border-b border-slate-100 px-5 py-4 dark:border-slate-800">
          <div>
            <p className="text-[10px] font-semibold uppercase tracking-[0.24em] text-emerald-700 dark:text-emerald-300">
              Artifact Drawer
            </p>
            <h2 className="mt-1 text-lg font-semibold text-slate-950 dark:text-slate-50">Files, packets, and outputs</h2>
            <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
              Uploads remain task context until formally ingested.
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-full p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-4">
          {artifacts.length > 0 ? artifacts.map(artifact => (
            <article
              key={artifact.id}
              className="rounded-2xl border border-slate-200/80 bg-slate-50/80 p-4 dark:border-slate-800 dark:bg-slate-900/50"
            >
              <div className="flex items-start justify-between gap-3">
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-2">
                    <h3 className="text-sm font-semibold text-slate-950 dark:text-slate-50">{artifact.title}</h3>
                    <WorkbenchChip value={artifact.trustState} />
                  </div>
                  <p className="mt-2 text-xs leading-relaxed text-slate-500 dark:text-slate-400">{artifact.detail}</p>
                  <p className="mt-2 text-[10px] uppercase tracking-wide text-slate-400 dark:text-slate-500">
                    {formatWorkbenchLabel(artifact.kind)} / {formatWorkbenchLabel(artifact.source)}
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => onIngest(artifact)}
                  disabled={busyKey === `artifact:${artifact.id}`}
                  className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-emerald-200 bg-emerald-50 px-3 py-1.5 text-[11px] font-semibold text-emerald-800 transition hover:bg-emerald-100 disabled:cursor-wait disabled:opacity-70 dark:border-emerald-900/70 dark:bg-emerald-950/30 dark:text-emerald-200"
                >
                  <UploadCloud className="h-3.5 w-3.5" />
                  {busyKey === `artifact:${artifact.id}` ? 'Profiling...' : 'Ingest'}
                </button>
              </div>
            </article>
          )) : (
            <div className="rounded-2xl border border-dashed border-slate-200 bg-slate-50 px-4 py-8 text-center text-sm text-slate-500 dark:border-slate-800 dark:bg-slate-900/45 dark:text-slate-400">
              No scoped artifacts yet. Attach files or ask REEVU to generate an evidence packet.
            </div>
          )}
        </div>
        <div className="border-t border-slate-100 p-4 dark:border-slate-800">
          <button
            type="button"
            onClick={onOpenCases}
            className="w-full rounded-2xl bg-slate-950 px-4 py-3 text-sm font-semibold text-white transition hover:bg-emerald-700 dark:bg-emerald-500 dark:text-slate-950 dark:hover:bg-emerald-400"
          >
            Open Case Files
          </button>
        </div>
      </aside>
    </div>
  )
}

export function ReevuApprovalTray({
  isOpen,
  gates,
  busyKey,
  onClose,
  onDecision,
  onExecution,
}: {
  isOpen: boolean
  gates: ReevuApprovalGate[]
  busyKey: string | null
  onClose: () => void
  onDecision: (gate: ReevuApprovalGate, action: ReevuApprovalDecisionAction) => Promise<void> | void
  onExecution: (gate: ReevuApprovalGate) => Promise<void> | void
}) {
  if (!isOpen) return null

  const actions: Array<{ action: ReevuApprovalDecisionAction; label: string }> = [
    { action: 'approved', label: 'Approve' },
    { action: 'rejected', label: 'Reject' },
    { action: 'reviewed', label: 'Reviewed' },
    { action: 'escalated', label: 'Escalate' },
  ]

  return (
    <div className="fixed inset-0 z-40 bg-slate-950/25 backdrop-blur-sm" onMouseDown={onClose}>
      <aside
        className="ml-auto flex h-full w-full max-w-md flex-col border-l border-slate-200 bg-white shadow-2xl shadow-slate-950/20 dark:border-slate-800 dark:bg-slate-950"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <div className="flex items-start justify-between gap-3 border-b border-slate-100 px-5 py-4 dark:border-slate-800">
          <div>
            <p className="text-[10px] font-semibold uppercase tracking-[0.24em] text-amber-700 dark:text-amber-300">
              Approval Tray
            </p>
            <h2 className="mt-1 text-lg font-semibold text-slate-950 dark:text-slate-50">Human execution control</h2>
            <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
              High-impact actions are blocked unless approval is explicit.
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-full p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-4">
          {gates.length > 0 ? gates.map(gate => (
            <article
              key={gate.id}
              className="rounded-2xl border border-amber-200/80 bg-amber-50/75 p-4 dark:border-amber-900/70 dark:bg-amber-950/20"
            >
              <div className="flex items-start justify-between gap-3">
                <div>
                  <h3 className="text-sm font-semibold text-amber-950 dark:text-amber-100">{gate.title}</h3>
                  <p className="mt-1 text-xs leading-relaxed text-amber-800 dark:text-amber-200">{gate.reason}</p>
                </div>
                <ShieldCheck className="h-4 w-4 shrink-0 text-amber-600 dark:text-amber-300" />
              </div>
              <div className="mt-3 flex flex-wrap gap-1.5">
                <WorkbenchChip value={gate.status} />
                <WorkbenchChip value={gate.trustState} />
                {gate.toolDisplayName && <WorkbenchChip value={gate.toolDisplayName} />}
              </div>
              <div className="mt-3 grid grid-cols-2 gap-2">
                {actions.map(action => (
                  <button
                    key={action.action}
                    type="button"
                    onClick={() => void onDecision(gate, action.action)}
                    disabled={busyKey !== null}
                    className="rounded-xl border border-amber-200 bg-white/85 px-3 py-2 text-[11px] font-semibold text-amber-800 transition hover:bg-white disabled:cursor-wait disabled:opacity-60 dark:border-amber-900/70 dark:bg-slate-950/45 dark:text-amber-200"
                  >
                    {action.label}
                  </button>
                ))}
              </div>
              <button
                type="button"
                onClick={() => void onExecution(gate)}
                disabled={busyKey === `execution:${gate.id}`}
                className="mt-2 w-full rounded-xl border border-slate-200 bg-white/90 px-3 py-2 text-[11px] font-semibold text-slate-700 transition hover:border-emerald-200 hover:text-emerald-700 disabled:cursor-wait disabled:opacity-60 dark:border-slate-800 dark:bg-slate-950/50 dark:text-slate-200 dark:hover:border-emerald-900 dark:hover:text-emerald-300"
              >
                {busyKey === `execution:${gate.id}` ? 'Recording receipt...' : 'Queue execution receipt'}
              </button>
            </article>
          )) : (
            <div className="rounded-2xl border border-dashed border-slate-200 bg-slate-50 px-4 py-8 text-center text-sm text-slate-500 dark:border-slate-800 dark:bg-slate-900/45 dark:text-slate-400">
              No approval gates in the current run.
            </div>
          )}
        </div>
      </aside>
    </div>
  )
}
