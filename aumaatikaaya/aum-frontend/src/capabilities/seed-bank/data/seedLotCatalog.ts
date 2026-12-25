import { z } from 'zod'
import type { BrAPIListResponse, BrAPIResponse } from '@/lib/api/core/types'
import type { useAuthStore } from '@/platform/auth/auth'
import { platformTransport } from '@/platform/auth/transport'
import { vaultScope } from './vaultRegistry'

export interface SeedLotIdentity {
  seedLotDbId: string
  seedLotName: string
  contentMixture?: Array<{ germplasmDbId: string; germplasmName: string; mixturePercentage: number }>
}

export interface LotRegistrationInput {
  request_id: string
  accession_id: string
  lot_number: string
  reason: string
}

const receiptSchema = z.object({
  request_id: z.string().uuid(),
  accession_id: z.string().uuid(),
  lot_id: z.string().uuid(),
  lot_number: z.string().min(1),
  reason: z.string().min(1),
  actor_issuer: z.string().min(1),
  actor_subject: z.string().min(1),
  recorded_at_ms: z.number().int().positive().max(8_640_000_000_000_000),
})

export function seedLotScope(auth: ReturnType<typeof useAuthStore.getState>) {
  return auth.user?.permissions?.includes('germplasm:accession:read') ? vaultScope(auth) : null
}

export const seedLotCatalogKey = (scope: string) => ['seed-bank', 'seed-lot-catalog', scope] as const
export const seedLotListKey = (scope: string, accession: string | null, page: number) =>
  [...seedLotCatalogKey(scope), 'list', accession, page] as const
const native = '/api/v2/germplasm/seed-lots'
const path = '/brapi/v2/seedlots'

export const seedLotCatalog = {
  async register(input: LotRegistrationInput) {
    const body = await platformTransport.post<unknown>(`${native}/registrations`, input)
    const receipt = receiptSchema.safeParse(body).data
    if (!receipt || receipt.request_id !== input.request_id || receipt.accession_id !== input.accession_id ||
        receipt.lot_number !== input.lot_number || receipt.reason !== input.reason) {
      throw new Error('Receipt does not match the submitted registration. Retry the unchanged form.')
    }
    return receipt
  },
  async registration(id: string, signal: AbortSignal) {
    const body = await platformTransport.get<unknown>(
      `${native}/${encodeURIComponent(id)}/registration`, { signal, cache: 'no-store' },
    )
    if (body === null) return null
    const receipt = receiptSchema.safeParse(body).data
    if (!receipt || receipt.lot_id !== id) throw new Error('Receipt does not match the selected lot.')
    return receipt
  },
  list(page: number, accessionId: string | null, signal: AbortSignal) {
    const query = new URLSearchParams({ page: String(page), pageSize: '50' })
    if (accessionId !== null) query.set('germplasmDbId', accessionId)
    return platformTransport.get<BrAPIListResponse<SeedLotIdentity>>(
      `${path}?${query}`, { signal, cache: 'no-store' },
    )
  },
  async get(id: string, signal: AbortSignal) {
    const response = await platformTransport.get<BrAPIResponse<SeedLotIdentity>>(
      `${path}/${encodeURIComponent(id)}`, { signal, cache: 'no-store' },
    )
    if (response.result.seedLotDbId !== id) {
      throw new Error('Expected the selected seed lot.')
    }
    return response
  },
}
