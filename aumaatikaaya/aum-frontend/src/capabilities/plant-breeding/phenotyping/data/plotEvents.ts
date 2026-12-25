import { z } from 'zod'
import { platformTransport } from '@/platform/auth/transport'

export interface PlotEventInput {
  observation_unit_id: string
  request_id: string
  name: string
  event_type: string
  observed_time: string
  measurement_value: string
  measurement_unit: string
}

const uuid = z.string().uuid()
const eventSchema = z.object({
  id: uuid,
  study_id: uuid,
  observation_unit_id: uuid,
  name: z.string(),
  event_type: z.string(),
  observed_time: z.string(),
  measurement_value: z.string(),
  measurement_unit: z.string(),
  actor: z.object({ email: z.string(), issuer: z.string(), subject: z.string() }),
  recorded_at_ms: z.number().int(),
})

type PlotEvent = z.infer<typeof eventSchema>

function eventPath(studyId: string) {
  return `/api/v2/phenotyping/studies/${encodeURIComponent(studyId)}/plot-events`
}

export const plotEventPageSize = 50

export const plotEvents = {
  list: async (studyId: string, plotId: string, page: number, signal: AbortSignal) => {
    const filters = new URLSearchParams({
      observation_unit_id: plotId,
      limit: String(plotEventPageSize),
      offset: String(page * plotEventPageSize),
    })
    const { data, headers } = await platformTransport.getJsonWithHeaders(
      `${eventPath(studyId)}?${filters}`, { signal, cache: 'no-store' },
    )
    const rows = z.array(eventSchema).safeParse(data)
    const receipt = headers.get('x-plot-event-read-id')
    const total = headers.get('x-plot-event-total')
    const remaining = Number(total) - page * plotEventPageSize
    if (!rows.success || !total || !/^\d+$/.test(total) || !Number.isSafeInteger(Number(total)) ||
        rows.data.length !== Math.max(0, Math.min(remaining, plotEventPageSize)) ||
        rows.data.some(row => row.study_id !== studyId || row.observation_unit_id !== plotId) ||
        (rows.data.length ? !uuid.safeParse(receipt).success : receipt !== null)) {
      throw new Error('Could not verify the plot events and their read receipt. Reload the page and try again.')
    }
    return { rows: rows.data, receipt, hasNext: remaining > plotEventPageSize }
  },
  record: (studyId: string, input: PlotEventInput) => platformTransport.post<PlotEvent>(eventPath(studyId), input),
}
