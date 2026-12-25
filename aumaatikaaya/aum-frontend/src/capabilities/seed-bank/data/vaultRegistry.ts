import { z } from 'zod'
import { platformTransport } from '@/platform/auth/transport'
import type { useAuthStore } from '@/platform/auth/auth'

const endpoint = '/api/v2/seed-bank/vaults'
const registration = z.object({
  request_id: z.string().uuid(),
  actor_issuer: z.string(),
  actor_subject: z.string(),
  recorded_at_ms: z.number().int(),
  reason: z.string().nullable(),
})
const vault = z.object({
  id: z.string().uuid(),
  name: z.string(),
  location: z.string().nullable(),
  registration: registration.optional(),
})

export function vaultScope({ authProvider, user }: ReturnType<typeof useAuthStore.getState>) {
  return user ? JSON.stringify([authProvider, user.id, user.tenant_id, user.organization_id,
    user.permissions?.includes('seedbank:movement:read')]) : null
}

export function vaultLabel(name: string, location?: string | null) {
  return location ? name + ' · ' + location : name
}

export const vaultRegistry = {
  key: (scope: string) => ['seed-bank', 'vaults', scope] as const,
  list: async (signal: AbortSignal) =>
    vault.array().parse(await platformTransport.get<unknown>(endpoint, { signal })),
  register: async (input: { name: string; location: string; reason: string; request_id: string }) => {
    const saved = vault.extend({ registration }).parse(await platformTransport.post<unknown>(endpoint, input))
    if (saved.registration.request_id !== input.request_id) throw new Error('Vault receipt does not match the request.')
    return saved
  },
}
