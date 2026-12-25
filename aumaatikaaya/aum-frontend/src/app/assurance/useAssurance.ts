import { useQuery } from '@tanstack/react-query'
import type { AssuranceManifest } from '../../../scripts/assurance/schema'
import { manifestPath } from './paths'

export function useAssurance() {
  return useQuery({
    queryKey: ['module-assurance'],
    queryFn: async ({ signal }): Promise<AssuranceManifest> => {
      const response = await fetch(manifestPath, { signal, cache: 'no-store' })
      if (!response.ok) throw new Error('Assurance records are unavailable. See the local Vite log.')
      return response.json()
    },
    retry: false,
    staleTime: 0,
    refetchInterval: 30_000,
  })
}
