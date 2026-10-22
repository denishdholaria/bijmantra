import { describe, expect, it } from 'vitest'

import { ApiError, ApiErrorType } from './api-errors'
import { queryClient } from './query-client'

const retryPolicy = queryClient.getDefaultOptions().queries?.retry

describe('shared query retry policy', () => {
  it('retries transient API failures no more than twice', () => {
    expect(retryPolicy).toBeTypeOf('function')
    if (typeof retryPolicy !== 'function') return

    const unavailable = new ApiError('Unavailable', ApiErrorType.SERVICE_UNAVAILABLE, 503, undefined, {}, true)
    expect(retryPolicy(0, unavailable)).toBe(true)
    expect(retryPolicy(1, unavailable)).toBe(true)
    expect(retryPolicy(2, unavailable)).toBe(false)
  })

  it('does not retry permanent client errors', () => {
    expect(retryPolicy).toBeTypeOf('function')
    if (typeof retryPolicy !== 'function') return

    for (const [type, status] of [
      [ApiErrorType.UNAUTHORIZED, 401],
      [ApiErrorType.FORBIDDEN, 403],
      [ApiErrorType.NOT_FOUND, 404],
      [ApiErrorType.UNPROCESSABLE_ENTITY, 422],
    ] as const) {
      const error = new ApiError('Client error', type, status)
      expect(retryPolicy(0, error)).toBe(false)
    }
  })

  it('retries native network errors but not aborts', () => {
    expect(retryPolicy).toBeTypeOf('function')
    if (typeof retryPolicy !== 'function') return

    expect(retryPolicy(0, new TypeError('Failed to fetch'))).toBe(true)
    expect(retryPolicy(0, new TypeError("Cannot read properties of undefined"))).toBe(false)
    const cancelled = new DOMException('Aborted', 'AbortError')
    expect(retryPolicy(0, cancelled)).toBe(false)
  })
})