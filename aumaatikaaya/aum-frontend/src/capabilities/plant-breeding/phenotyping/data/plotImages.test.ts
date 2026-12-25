import { describe, expect, it, vi } from 'vitest'
import { platformTransport } from '@/platform/auth/transport'
import { plotImages } from './plotImages'

vi.mock('@/platform/auth/transport', () => ({ platformTransport: { get: vi.fn(), request: vi.fn() } }))

const study = crypto.randomUUID()
const plot = crypto.randomUUID()
const file = new File(['abc'], 'plot.png', { type: 'image/png' })
const image = {
  id: crypto.randomUUID(), study_id: study, observation_unit_id: plot,
  capture_source: 'Plot camera', content_type: 'image/png', width: 1, height: 1,
  byte_length: file.size, sha256: 'a'.repeat(64),
  actor_issuer: 'local', actor_subject: 'writer', uploaded_at_ms: 1795680900000,
}

describe('plot image identity', () => {
  it.each([
    { study_id: crypto.randomUUID() }, { observation_unit_id: crypto.randomUUID() },
  ])('rejects a gallery page containing a different plot or study %o', async change => {
    vi.mocked(platformTransport.get).mockResolvedValueOnce([image, { ...image, ...change }])
    await expect(plotImages.list(study, plot, 0, new AbortController().signal)).rejects.toThrow()
  })

  it.each([
    { study_id: crypto.randomUUID() }, { observation_unit_id: crypto.randomUUID() },
    { sha256: 'b'.repeat(64) }, { capture_source: 'Other camera' }, { byte_length: file.size + 1 },
    { uploaded_at_ms: 0 }, { uploaded_at_ms: Number.MAX_SAFE_INTEGER }, { id: null },
  ])('keeps the upload unconfirmed when the receipt differs %o', async change => {
    vi.mocked(platformTransport.request).mockResolvedValueOnce({ ...image, ...change })
    await expect(plotImages.upload(study, plot, image.capture_source, crypto.randomUUID(), file, image.sha256))
      .rejects.toThrow(/Retry with the same file and capture source/)
  })

  it('accepts a matching receipt with a server-generated image ID', async () => {
    vi.mocked(platformTransport.request).mockResolvedValueOnce(image)
    await expect(plotImages.upload(study, plot, image.capture_source, crypto.randomUUID(), file, image.sha256))
      .resolves.toEqual(image)
  })
})

it('recovers only through the dedicated endpoint without falling back to a new upload', async () => {
  const request = vi.mocked(platformTransport.request)
  request.mockClear()
  const key = crypto.randomUUID()
  request.mockRejectedValueOnce(new Error('Reservation unavailable'))
  await expect(plotImages.upload(study, plot, image.capture_source, key, file, image.sha256, 'recover'))
    .rejects.toThrow('Reservation unavailable')
  expect(request).toHaveBeenCalledTimes(1)
  expect(request).toHaveBeenCalledWith(
    `/api/v2/phenotyping/studies/${study}/plots/${plot}/images/recover?capture_source=Plot+camera`,
    expect.objectContaining({ method: 'POST', body: file, headers: expect.objectContaining({ 'Idempotency-Key': key }) }),
  )
})
