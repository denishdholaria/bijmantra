import { createContext, useContext } from 'react'
import type { useAuthStore } from '@/platform/auth/auth'
import { ApiError } from '@/shared/lib/api-errors'

type Auth = ReturnType<typeof useAuthStore.getState>
export const canReadAccessions = ({ user }: Auth) => !!user?.permissions?.includes('germplasm:accession:read')
export const canWriteAccessions = ({ user }: Auth) => !!user?.permissions?.includes('germplasm:accession:write')

export function accessionScope(auth: Auth) {
  const { authProvider, user } = auth
  return JSON.stringify([authProvider, user?.id, user?.tenant_id, user?.organization_id,
    canReadAccessions(auth), canWriteAccessions(auth)])
}

// A read can be denied before a refreshed membership reaches the browser.
// Only invalidate the open accession view, never the entire login session.
export const AccessionReadDenied = createContext<() => void>(() => {})

export function useAccessionRead() {
  const deny = useContext(AccessionReadDenied)
  return async <T>(request: Promise<T>): Promise<T> => {
    try {
      return await request
    } catch (error) {
      if (error instanceof ApiError && (error.statusCode === 401 || error.statusCode === 403)) deny()
      throw error
    }
  }
}
