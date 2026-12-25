export interface ApiPagination {
  total: number
  limit: number
  offset: number
  next_cursor: string | null
}

export interface ApiResponse<T> {
  data: T
  pagination: ApiPagination | null
}

export function unwrapApiResponse<T>(response: ApiResponse<T> | T): T {
  if (response && typeof response === 'object' && 'data' in response) {
    return (response as ApiResponse<T>).data
  }
  return response as T
}

export function requireApiList<T>(response: unknown, resource: string): T[] {
  if (!Array.isArray(response)) {
    throw new Error(`Expected a list of ${resource} from the server.`)
  }
  return response
}

export function getNextCursor<T>(response: ApiResponse<T> | T): string | null {
  if (response && typeof response === 'object' && 'pagination' in response) {
    return (response as ApiResponse<T>).pagination?.next_cursor ?? null
  }
  return null
}
