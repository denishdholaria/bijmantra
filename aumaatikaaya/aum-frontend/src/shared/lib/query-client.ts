import { QueryClient } from '@tanstack/react-query'
import { ApiError } from './api-errors'

export function shouldRetryQuery(failureCount: number, error: unknown): boolean {
  if (failureCount >= 2) return false
  if (error instanceof ApiError) return error.isRetryable
  if (error instanceof TypeError) {
    return /fetch|network|connection|load failed/i.test(error.message)
  }
  if (error instanceof DOMException && error.name === 'AbortError') return false
  return false
}

export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 1000 * 60 * 5,
      retry: shouldRetryQuery,
      retryDelay: (failureCount) => Math.min(500 * 2 ** failureCount, 2000),
      refetchOnWindowFocus: false,
      // In the preview environment, many endpoints return 404 because the full
      // backend is not running. Normalise those errors so pages can detect them
      // and render PreviewUnavailable instead of a raw error message.
      throwOnError: false,
    },
  },
})
