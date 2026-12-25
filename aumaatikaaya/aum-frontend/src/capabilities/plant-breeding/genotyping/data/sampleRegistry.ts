import { platformTransport } from '@/platform/auth/transport'
import type { Sample } from '@/types/generated/Sample'
import type { RegisterSample } from '@/types/generated/RegisterSample'

const path = '/api/v2/genotyping/samples'
export const sampleRegistryKey = ['genotyping-sample-registry'] as const

export const sampleRegistry = {
  list: (limit: number, offset: number, signal: AbortSignal) =>
    platformTransport.get<Sample[]>(`${path}?limit=${limit}&offset=${offset}`, { signal }),
  get: (id: string, signal: AbortSignal) =>
    platformTransport.get<Sample>(`${path}/${encodeURIComponent(id)}`, { signal }),
  register: (sample: RegisterSample) => platformTransport.post<Sample>(path, sample),
}
