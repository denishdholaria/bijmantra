import { useId, useState } from 'react'
import { accessionScope, useAccessionRead } from '../../hooks/useAccessionRead'
import { useQuery } from '@tanstack/react-query'
import { ChevronDown, History } from 'lucide-react'
import { useAuthStore } from '@/platform/auth/auth'
import { Button } from '@/shared/ui/button'
import { accessionCatalog } from '../../data/accessionCatalog'

function EventTime({ value }: { value: string }) {
  // PostgreSQL returns timestamptz text, the development store returns epoch seconds.
  const instant = /^\d+$/.test(value)
    ? new Date(Number(value) * 1000)
    : new Date(value.replace(' ', 'T').replace(/([+-]\d\d)$/, '$1:00'))
  if (Number.isNaN(instant.getTime())) return <span>{value}</span>
  return <time dateTime={instant.toISOString()}>
    {instant.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'long' })}
  </time>
}

function Events({ id }: { id: string }) {
  const scope = useAuthStore(accessionScope)
  const read = useAccessionRead()
  const history = useQuery({
    queryKey: ['seed-bank', 'lifecycle-events', scope, id],
    queryFn: ({ signal }) => read(accessionCatalog.lifecycle(id, signal)),
    retry: false,
    gcTime: 0,
  })
  if (history.isPending) return <p role="status">Loading status history…</p>
  if (history.isError) return <div role="alert">
    Unable to load status history. Check your connection and accession read access.
    <Button type="button" variant="link" onClick={() => void history.refetch()}>Retry</Button>
  </div>
  if (!history.data.length) return <p>No retirements or restorations recorded.</p>
  return (
    <ol className="max-h-80 space-y-3 overflow-y-auto py-2" aria-label="Status history, newest first">
      {history.data.slice().reverse().map(event => (
        <li key={event.id} className="space-y-1 break-words border-l-2 border-primary/40 pl-3">
          <div className="flex flex-wrap items-baseline justify-between gap-x-3">
            <strong>{event.event_type === 'retired' ? 'Retired' : 'Restored'}</strong>
            <span className="text-xs text-muted-foreground"><EventTime value={event.occurred_at} /></span>
          </div>
          <p>{event.reason || 'Reason not recorded'}</p>
          {event.note && <p className="whitespace-pre-wrap">{event.note}</p>}
          <p className="break-all text-xs text-muted-foreground">
            {event.actor_id ? <>Account <code>{event.actor_id}</code></> : 'Account not recorded'}
          </p>
        </li>
      ))}
    </ol>
  )
}

export function AccessionHistory({ id }: { id: string }) {
  const [open, setOpen] = useState(false)
  const panel = useId()
  return (
    <div className="text-sm">
      <Button type="button" variant="outline" aria-expanded={open} aria-controls={panel}
        onClick={() => setOpen(current => !current)}>
        <History aria-hidden className="mr-2 size-4" />
        {open ? 'Hide' : 'Show'} status history
        <ChevronDown aria-hidden className={open ? 'ml-2 size-4 rotate-180' : 'ml-2 size-4'} />
      </Button>
      <div id={panel} hidden={!open} className="mt-2">
        {open && <Events id={id} />}
      </div>
    </div>
  )
}
