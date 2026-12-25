import { z } from 'zod'
import { platformTransport } from '@/platform/auth/transport'

export const plotImageRead = 'phenotyping:plot-image:read'
export const plotImageWrite = 'phenotyping:plot-image:write'
export const plotImagePageSize = 20
export const maxPlotImageBytes = 2 * 1024 * 1024

const imageMetadata = z.object({
  id: z.string().uuid(),
  study_id: z.string().uuid(),
  observation_unit_id: z.string().uuid(),
  capture_source: z.string(),
  content_type: z.literal('image/png'),
  byte_length: z.number().int().positive(),
  width: z.number().int().positive(),
  height: z.number().int().positive(),
  sha256: z.string().regex(/^[0-9a-f]{64}$/),
  actor_issuer: z.string(),
  actor_subject: z.string(),
  uploaded_at_ms: z.number().int().positive().max(8_640_000_000_000_000),
})
export type PlotImageMetadata = z.infer<typeof imageMetadata>

function collection(study: string, plot: string) {
  return `/api/v2/phenotyping/studies/${encodeURIComponent(study)}/plots/${encodeURIComponent(plot)}/images`
}

export async function plotImageDigest(file: Blob) {
  const digest = await crypto.subtle.digest('SHA-256', await file.arrayBuffer())
  return Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('')
}

function scopedImage(study: string, plot: string) {
  return imageMetadata.extend({
    study_id: z.literal(study),
    observation_unit_id: z.literal(plot),
  })
}

export const plotImages = {
  async list(study: string, plot: string, page: number, signal: AbortSignal) {
    const filter = new URLSearchParams({
      offset: String(page * plotImagePageSize), limit: String(plotImagePageSize + 1),
    })
    const response = await platformTransport.get(`${collection(study, plot)}?${filter}`, { signal })
    const pageData = scopedImage(study, plot).array().safeParse(response)
    if (!pageData.success) throw new Error('Could not verify the image list for this plot. Reload the page to try again.')
    return pageData.data
  },
  async upload(study: string, plot: string, source: string, requestId: string, file: File, sha256: string, mode: 'upload' | 'recover' = 'upload') {
    const query = new URLSearchParams({ capture_source: source })
    const path = collection(study, plot) + (mode === 'recover' ? '/recover' : '')
    const response = await platformTransport.request(`${path}?${query}`, {
      method: 'POST',
      headers: { 'Content-Type': 'image/png', 'Idempotency-Key': requestId },
      body: file,
    })
    const receipt = scopedImage(study, plot).extend({
      capture_source: z.literal(source),
      byte_length: z.literal(file.size),
      sha256: z.literal(sha256),
    }).safeParse(response)
    if (!receipt.success) {
      throw new Error('Could not verify the image receipt for this plot. Retry with the same file and capture source.')
    }
    return receipt.data
  },
  async content(image: PlotImageMetadata, signal?: AbortSignal) {
    const path = `${collection(image.study_id, image.observation_unit_id)}/${encodeURIComponent(image.id)}/content`
    const blob = await platformTransport.getBlob(path, 'image/png', signal)
    if (blob.size !== image.byte_length || await plotImageDigest(blob) !== image.sha256) {
      throw new Error('The image checksum did not match its saved metadata.')
    }
    signal?.throwIfAborted()
    return blob
  },
}
