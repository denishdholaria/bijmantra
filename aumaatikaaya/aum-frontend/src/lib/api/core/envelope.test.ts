import { describe, expect, it } from 'vitest'

import { getNextCursor, unwrapApiResponse } from './envelope'

describe('API response envelope helpers', () => {
  it('unwraps enveloped data', () => {
    expect(unwrapApiResponse({ data: { id: 1 }, pagination: null })).toEqual({ id: 1 })
  })

  it('returns raw data when no envelope is present', () => {
    expect(unwrapApiResponse({ id: 2 })).toEqual({ id: 2 })
  })

  it('extracts next cursor', () => {
    expect(getNextCursor({ data: [], pagination: { total: 0, limit: 10, offset: 0, next_cursor: 'abc' } })).toBe('abc')
    expect(getNextCursor({ id: 2 })).toBeNull()
  })
})