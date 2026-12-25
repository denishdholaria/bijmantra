import { useRef, useState, type FormEvent } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { useAuthStore } from '@/platform/auth/auth'
import { ApiError } from '@/shared/lib/api-errors'
import { plotEvents, type PlotEventInput } from '../../data/plotEvents'

function eventWriterScope() {
  const { authProvider, user } = useAuthStore.getState()
  return user ? JSON.stringify([authProvider, user.id, user.tenant_id ?? user.organization_id]) : null
}

export function StudyPlotEvents({ studyId, plot }: { studyId: string; plot: { id: string; name: string } }) {
  const plotId = plot.id
  const queryClient = useQueryClient()
  const [page, setPage] = useState(0)
  const retry = useRef<{ key: string; id: string } | null>(null)
  const reader = useAuthStore(state => state.user)
  const provider = useAuthStore(state => state.authProvider)
  const queryKey = ['plot-events', provider, reader?.id, reader?.tenant_id ?? reader?.organization_id, studyId, plotId]
  const events = useQuery({
    queryKey: [...queryKey, page],
    enabled: !!reader,
    gcTime: 0,
    retry: false,
    queryFn: ({ signal }) => plotEvents.list(studyId, plotId, page, signal),
  })
  const current = events.isSuccess && !events.isFetching ? events.data : undefined
  const save = useMutation({
    mutationFn: async (input: Omit<PlotEventInput, 'request_id'>) => {
      const scope = eventWriterScope()
      const payload = new TextEncoder().encode(JSON.stringify([scope, studyId, input]))
      const digest = await crypto.subtle.digest('SHA-256', payload)
      const key = 'plot-event:' + Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('')
      if (eventWriterScope() !== scope) throw new Error('The active account or organization changed. Reopen this plot and retry.')

      let requestId = retry.current?.key === key ? retry.current.id : crypto.randomUUID()
      if (scope) {
        try {
          requestId = sessionStorage.getItem(key) ?? requestId
          sessionStorage.setItem(key, requestId)
        } catch {
          // Keep the active attempt retryable when session storage is disabled.
        }
      }
      retry.current = { key, id: requestId }
      const saved = await plotEvents.record(studyId, { ...input, request_id: requestId })
      if (retry.current?.id === requestId) retry.current = null
      if (scope) {
        try {
          if (sessionStorage.getItem(key) === requestId) sessionStorage.removeItem(key)
        } catch {
          // PostgreSQL has already acknowledged the event.
        }
      }
      return saved
    },
  })

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (save.isPending) return
    const form = event.currentTarget
    const fields = new FormData(form)
    const input = {
      observation_unit_id: plotId,
      name: String(fields.get('name')).trim(),
      event_type: String(fields.get('event_type')).trim(),
      observed_time: String(fields.get('observed_time')).trim(),
      measurement_value: String(fields.get('measurement_value')).trim(),
      measurement_unit: String(fields.get('measurement_unit')).trim(),
    }
    save.mutate(input, {
      onSuccess: () => {
        form.reset()
        setPage(0)
        void queryClient.invalidateQueries({ queryKey })
      },
    })
  }

  return <Card aria-labelledby="plot-events-title">
    <CardHeader>
      <CardTitle id="plot-events-title">Plot Events</CardTitle>
      <CardDescription>Selected plot {plot.name}</CardDescription>
    </CardHeader>
    <CardContent className="space-y-4">
      <form onSubmit={submit} className="space-y-3">
        <fieldset disabled={save.isPending} className="grid gap-3 sm:grid-cols-2">
          <div><Label htmlFor="plot-event-name">Event name</Label><Input id="plot-event-name" name="name" maxLength={160} required /></div>
          <div><Label htmlFor="plot-event-type">Event type</Label><Input id="plot-event-type" name="event_type" placeholder="soil_temperature" pattern="[a-z0-9_\-]+" maxLength={64} required /></div>
          <div className="sm:col-span-2"><Label htmlFor="plot-event-time">Observed time with UTC offset</Label><Input id="plot-event-time" name="observed_time" placeholder="2026-11-26T09:15:00+01:00" maxLength={40} required /></div>
          <div><Label htmlFor="plot-event-value">Measurement value</Label><Input id="plot-event-value" name="measurement_value" inputMode="decimal" maxLength={64} required /></div>
          <div><Label htmlFor="plot-event-unit">Measurement unit</Label><Input id="plot-event-unit" name="measurement_unit" placeholder="°C" maxLength={24} required /></div>
        </fieldset>
        <Button type="submit" disabled={save.isPending}>{save.isPending ? 'Saving…' : 'Record plot event'}</Button>
        {save.isError && <div role="alert" className="text-sm text-destructive">
          <p>{save.error.message}</p>
          {save.error instanceof ApiError && save.error.isRetryable &&
            <p>Retry the same event details in this tab to recover the submission.</p>}
        </div>}
        {save.isSuccess && <p role="status" className="text-sm">Plot event saved.</p>}
      </form>
      {(events.isPending || events.isFetching) && <p role="status" className="text-sm">Loading plot events…</p>}
      {events.isError && <div className="space-y-2">
        <p role="alert" className="text-sm text-destructive">{events.error.message}</p>
        <Button type="button" variant="outline" onClick={() => void events.refetch()}>Retry loading events</Button>
      </div>}
      {current?.rows.length === 0 && <p className="text-sm text-muted-foreground">No events recorded for this plot.</p>}
      {current?.receipt && <p className="break-all text-xs text-muted-foreground">
        Read receipt <code aria-label="Plot event read receipt">{current.receipt}</code>
      </p>}
      {!!current?.rows.length && <ul className="divide-y">
        {current.rows.map(event => <li key={event.id} className="space-y-1 py-3">
          <p className="font-medium">{event.name}</p>
          <p className="text-sm">{event.measurement_value} {event.measurement_unit} · {event.event_type}</p>
          <p className="text-sm">Observed <time dateTime={event.observed_time}>{event.observed_time}</time></p>
          <p className="text-sm text-muted-foreground">Recorded by {event.actor.email || event.actor.subject} on <time dateTime={new Date(event.recorded_at_ms).toISOString()}>{new Date(event.recorded_at_ms).toLocaleString()}</time></p>
        </li>)}
      </ul>}
      {(page > 0 || current?.hasNext) && <div className="flex gap-2">
        <Button type="button" variant="outline" disabled={page === 0} onClick={() => setPage(page - 1)}>Previous events</Button>
        <Button type="button" variant="outline" disabled={!current?.hasNext} onClick={() => setPage(page + 1)}>Next events</Button>
      </div>}
    </CardContent>
  </Card>
}
