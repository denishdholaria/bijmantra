/**
 * ReevuModelPicker — chat-time model switcher.
 *
 * Purpose: let any authenticated user pick provider/model in one click,
 * without visiting superuser /ai-settings. Admin stays owner of keys,
 * enable/disable, and defaults; this picker only selects among the
 * already-configured providers reported by GET /api/v2/chat/status and
 * sends them per-request as preferred_provider/user_model.
 *
 * Non-responsibilities: no key handling, no provider CRUD, no routing-policy
 * writes, no live catalog refresh (backend status is the authority).
 */

import { useMemo } from 'react'
import { ChevronDown } from 'lucide-react'
import { cn } from '@/shared/lib/utils'
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectTrigger,
  SelectValue,
} from '@/shared/ui/select'
import {
  getReevuProviderDisplayName,
  type ReevuBackendStatus,
} from '@/platform/ai-runtime/reevu-backend-status'

export interface ReevuModelSelection {
  provider: string | null
  model: string | null
}

interface ReevuModelPickerProps {
  status: ReevuBackendStatus
  owner?: string
  selection: ReevuModelSelection
  onSelect: (selection: ReevuModelSelection) => void
  className?: string
  /** Q8: when a run is in flight, switching cost/speed class needs explicit confirm. */
  isProcessing?: boolean
}

const AUTO_VALUE = '__auto__'

function optionValue(provider: string, model: string | undefined): string {
  return model ? `${provider}::${model}` : provider
}

function parseOptionValue(value: string): ReevuModelSelection {
  if (value === AUTO_VALUE) return { provider: null, model: null }
  const sep = value.indexOf('::')
  if (sep === -1) return { provider: value, model: null }
  return { provider: value.slice(0, sep), model: value.slice(sep + 2) || null }
}

export function ReevuModelPicker({ status, owner, selection, onSelect, className, isProcessing = false }: ReevuModelPickerProps) {
  const options = useMemo(() => {
    const providers = status.providers ?? {}
    return Object.values(providers)
      .filter(option => option.configured || option.available)
      .sort((a, b) => {
        if (a.available !== b.available) return a.available ? -1 : 1
        return a.id.localeCompare(b.id)
      })
  }, [status.providers])

  const currentValue = selection.provider
    ? optionValue(selection.provider, selection.model ?? undefined)
    : AUTO_VALUE

  const currentLabel = selection.provider
    ? `${getReevuProviderDisplayName(selection.provider)}${selection.model ? ` · ${selection.model}` : ''}`
    : status.provider
      ? `Auto · ${getReevuProviderDisplayName(status.provider)}${status.model ? ` · ${status.model}` : ''}`
      : 'Auto'

  // Sept-2026 churn honesty: a persisted selection can rot when the upstream
  // model retires. Surface it instead of silently falling back server-side.
  // Q8: recent-3 below, read from the browser store maintained by useReevuChat.
  const recents = useMemo(() => {
    try {
      if (!owner || owner.startsWith('temporary:')) return []
      const raw = localStorage.getItem(`reevu_recent_models_v1:${owner}`)
      if (!raw) return []
      const list = JSON.parse(raw) as Array<{ provider: unknown; model: unknown }>
      return list
        .filter(entry => typeof entry.provider === 'string')
        .slice(0, 3)
        .map(entry => ({
          provider: entry.provider as string,
          model: typeof entry.model === 'string' ? entry.model : null,
        }))
        .filter(entry => options.some(option => option.id === entry.provider))
    } catch {
      return []
    }
  }, [options, owner])
  const selectionUnavailable = Boolean(
    selection.provider &&
      status.reachable &&
      options.length > 0 &&
      !options.some(
        option =>
          option.id === selection.provider &&
          option.available &&
          (selection.model == null || option.model == null || option.model === selection.model),
      ),
  )

  return (
    <Select
      value={currentValue}
      onValueChange={value => {
        // Q8: explicit confirm when switching mid-run — cost/speed class may change.
        if (isProcessing && value !== currentValue) {
          const ok = window.confirm('A run is in progress. Switch model for the next message?')
          if (!ok) return
        }
        onSelect(parseOptionValue(value))
      }}
      disabled={!status.reachable || options.length === 0}
    >
      <SelectTrigger
        className={cn(
          'h-8 w-auto gap-1.5 rounded-full border-slate-200 bg-white/70 px-2.5 text-[11px] font-medium text-slate-600 dark:border-slate-800 dark:bg-slate-950/50 dark:text-slate-300',
          selectionUnavailable && 'border-amber-300 text-amber-700 dark:border-amber-800 dark:text-amber-300',
          className,
        )}
        title={
          selectionUnavailable
            ? `Selected model unavailable — select Auto or a configured model (${currentLabel})`
            : status.reachable
              ? `Model: ${currentLabel}`
              : 'Model selection unavailable (backend unreachable)'
        }
        aria-label="Select REEVU model"
      >
        <ChevronDown className="h-3.5 w-3.5 text-slate-400" />
        <SelectValue placeholder="Auto">
          <span className="max-w-40 truncate">{selectionUnavailable ? `${currentLabel} (unavailable)` : currentLabel}</span>
        </SelectValue>
      </SelectTrigger>
      <SelectContent align="end" className="max-h-80 min-w-64">
        <SelectGroup>
          <SelectLabel>Routing</SelectLabel>
          <SelectItem value={AUTO_VALUE}>Auto (server default)</SelectItem>
        </SelectGroup>
        {recents.length > 0 && (
          <SelectGroup>
            <SelectLabel>Recent</SelectLabel>
            {recents.map(entry => (
              <SelectItem key={`recent-${entry.provider}-${entry.model ?? 'default'}`} value={optionValue(entry.provider, entry.model ?? undefined)}>
                {getReevuProviderDisplayName(entry.provider)}
                {entry.model ? ` · ${entry.model}` : ''}
              </SelectItem>
            ))}
          </SelectGroup>
        )}
        <SelectGroup>
          <SelectLabel>Configured providers</SelectLabel>
          {options.map(option => (
            <SelectItem
              key={option.id}
              value={optionValue(option.id, option.model)}
              disabled={!option.available}
            >
              {getReevuProviderDisplayName(option.id)}
              {option.model ? ` · ${option.model}` : ''}
              {!option.available ? ' (unavailable)' : ''}
            </SelectItem>
          ))}
        </SelectGroup>
      </SelectContent>
    </Select>
  )
}

export default ReevuModelPicker
