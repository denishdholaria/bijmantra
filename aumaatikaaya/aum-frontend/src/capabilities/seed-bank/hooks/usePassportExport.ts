import { useEffect, useRef } from 'react'
import { useMutation } from '@tanstack/react-query'
import { useAuthStore } from '@/platform/auth/auth'
import { accessionCatalog } from '../data/accessionCatalog'
import { accessionScope, canReadAccessions, useAccessionRead } from './useAccessionRead'

export function usePassportExport() {
  const scope = useAuthStore(accessionScope)
  const read = useAccessionRead()
  const pending = useRef<AbortController | null>(null)
  useEffect(() => () => pending.current?.abort(), [])

  return useMutation({
    mutationFn: async (target: { batchId: string } | { search: string }) => {
      pending.current?.abort()
      const controller = new AbortController()
      pending.current = controller
      const { signal } = controller
      const { blob, id, sha256 } = await read('batchId' in target
        ? accessionCatalog.exportPassportBatch(target.batchId, signal)
        : accessionCatalog.exportPassports(target.search, signal))
      const { downloadBlob } = await import('@/shared/lib/spreadsheet')
      // The response and checksum may have completed after a change of account.
      signal.throwIfAborted()
      const auth = useAuthStore.getState()
      if (accessionScope(auth) !== scope || !canReadAccessions(auth)) {
        throw new Error('Reopen the passport export with your current account.')
      }
      downloadBlob(blob, 'batchId' in target ? 'accession-passports-' + target.batchId + '.csv' : 'accession-passports.csv')
      return { id, sha256 }
    },
    retry: false,
    gcTime: 0,
  })
}
