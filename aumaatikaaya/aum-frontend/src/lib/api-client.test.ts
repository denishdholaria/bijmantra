/**
 * API Client Tests
 */

import { describe, it, expect, beforeEach, vi, afterEach } from 'vitest'

// We need to test the actual implementation, so we'll create a fresh instance
describe('APIClient', () => {
  let originalFetch: typeof globalThis.fetch

  beforeEach(() => {
    originalFetch = globalThis.fetch
    localStorage.clear()
  })

  afterEach(() => {
    globalThis.fetch = originalFetch
    vi.clearAllMocks()
  })

  describe('token management', () => {
    it('should store token in localStorage', async () => {
      // Import fresh instance
      const { apiClient } = await import('./api-client')
      
      apiClient.setToken('test-token')
      expect(localStorage.getItem('auth_token')).toBe('test-token')
    }, 15000)

    it('should remove token from localStorage when set to null', async () => {
      const { apiClient } = await import('./api-client')
      
      localStorage.setItem('auth_token', 'existing-token')
      apiClient.setToken(null)
      expect(localStorage.getItem('auth_token')).toBeNull()
    }, 15000)

    it('should return stored token', async () => {
      const { apiClient } = await import('./api-client')
      
      apiClient.setToken('my-token')
      expect(apiClient.getToken()).toBe('my-token')
    }, 15000)
  })

  describe('login', () => {
    it('should fail closed when backend is unavailable', async () => {
      globalThis.fetch = vi.fn().mockRejectedValue(new Error('Network error')) as typeof fetch
      
      // Re-import to get fresh instance
      vi.resetModules()
      const { apiClient } = await import('./api-client')
      
      await expect(apiClient.authService.login('demo@example.com', 'password')).rejects.toThrow(
        'Unable to reach the server. Check connectivity and try again.'
      )
    })

    it('should fail closed on server error (5xx)', async () => {
      globalThis.fetch = vi.fn().mockResolvedValue({
        ok: false,
        status: 502,
        json: () => Promise.resolve({ detail: 'Bad Gateway' }),
      })
      
      vi.resetModules()
      const { apiClient } = await import('./api-client')
      
      await expect(apiClient.authService.login('demo@example.com', 'password')).rejects.toThrow(
        'Bad Gateway'
      )
    })

    it('should discard legacy demo tokens during initialization', async () => {
      localStorage.setItem('auth_token', 'demo_legacy-token')

      vi.resetModules()
      const { apiClient } = await import('./api-client')

      expect(apiClient.getToken()).toBeNull()
      expect(localStorage.getItem('auth_token')).toBeNull()
    })
  })

  describe('service getters', () => {
    it('should lazily expose knowledge capability services', async () => {
      vi.resetModules()
      const { apiClient } = await import('./api-client')

      expect(apiClient.knowledgeGraphService).toBe(apiClient.knowledgeGraphService)
      expect(apiClient.researchAssetService).toBe(apiClient.researchAssetService)
    })
  })

  describe('BrAPI response types', () => {
    it('should have correct BrAPIResponse structure', async () => {
      const mockResponse = {
        metadata: {
          datafiles: [],
          pagination: { currentPage: 0, pageSize: 10, totalCount: 1, totalPages: 1 },
          status: [{ message: 'Success', messageType: 'INFO' }],
        },
        result: { data: [{ programDbId: '1', programName: 'Test' }] },
      }

      globalThis.fetch = vi.fn().mockResolvedValue(
        new Response(JSON.stringify(mockResponse), {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        })
      ) as typeof fetch

      vi.resetModules()
      const { apiClient } = await import('./api-client')
      apiClient.setToken('test-token')
      
      const result = await apiClient.programService.getPrograms()
      
      expect(result.metadata).toBeDefined()
      expect(result.metadata.pagination).toBeDefined()
      expect(result.result.data).toBeInstanceOf(Array)
    })

    it('should attach a trace id header to API requests', async () => {
      const fetchMock = vi.fn().mockResolvedValue(
        new Response(JSON.stringify({ result: { ok: true } }), {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        })
      )
      globalThis.fetch = fetchMock as typeof fetch

      vi.resetModules()
      const { apiClient } = await import('./api-client')

      await apiClient.get('/api/test')

      const [, init] = fetchMock.mock.calls[0]
      const headers = new Headers(init?.headers)

      expect(headers.get('X-Trace-Id')).toMatch(/^[a-f0-9]{32}$/)
    })
  })

  describe('auth error handling', () => {
    it('should validate an external token without calling the legacy auth endpoint', async () => {
      const fetchMock = vi.fn()
      globalThis.fetch = fetchMock as typeof fetch

      vi.resetModules()
      const { apiClient } = await import('./api-client')
      const validateExternalSession = vi.fn().mockResolvedValue(true)
      apiClient.setToken('keycloak-token')
      apiClient.setExternalSessionValidator(validateExternalSession)

      await expect(apiClient.validateToken()).resolves.toBe(true)

      expect(validateExternalSession).toHaveBeenCalledOnce()
      expect(fetchMock).not.toHaveBeenCalled()
      expect(localStorage.getItem('auth_token')).toBeNull()
    })

    it('should keep external bearer tokens out of localStorage', async () => {
      vi.resetModules()
      const { apiClient } = await import('./api-client')
      apiClient.setExternalSessionValidator(vi.fn().mockResolvedValue(true))
      apiClient.setToken('keycloak-token')

      expect(apiClient.getToken()).toBe('keycloak-token')
      expect(localStorage.getItem('auth_token')).toBeNull()
    })

    it('should clear token and dispatch unauthorized event on 401', async () => {
      const response = new Response(JSON.stringify({ message: 'Unauthorized' }), {
        status: 401,
        headers: {
          'Content-Type': 'application/json',
          'X-Trace-Id': 'unauthorized-trace-1234',
        },
      })
      globalThis.fetch = vi.fn().mockResolvedValue(response) as typeof fetch

      vi.resetModules()
      const dispatchEventSpy = vi.spyOn(window, 'dispatchEvent')
      const { apiClient } = await import('./api-client')

      apiClient.setToken('test-token')

      await expect(apiClient.get('/api/test')).rejects.toMatchObject({
        statusCode: 401,
        context: {
          traceId: 'unauthorized-trace-1234',
        },
      })

      expect(localStorage.getItem('auth_token')).toBeNull()
      expect(dispatchEventSpy).toHaveBeenCalledWith(expect.objectContaining({ type: 'auth:unauthorized' }))
    })

    it('should preserve token and avoid unauthorized event on 403', async () => {
      const response = new Response(JSON.stringify({ message: 'Forbidden' }), {
        status: 403,
        headers: {
          'Content-Type': 'application/json',
          'X-Trace-Id': 'forbidden-trace-5678',
        },
      })
      globalThis.fetch = vi.fn().mockResolvedValue(response) as typeof fetch

      vi.resetModules()
      const dispatchEventSpy = vi.spyOn(window, 'dispatchEvent')
      const { apiClient } = await import('./api-client')

      apiClient.setToken('test-token')

      await expect(apiClient.get('/api/test')).rejects.toMatchObject({
        statusCode: 403,
        context: {
          traceId: 'forbidden-trace-5678',
        },
      })

      expect(localStorage.getItem('auth_token')).toBe('test-token')
      expect(dispatchEventSpy).not.toHaveBeenCalledWith(expect.objectContaining({ type: 'auth:unauthorized' }))
    })

    it('should preserve the session when an endpoint returns 401 but the token is still valid', async () => {
      const endpointResponse = new Response(JSON.stringify({ message: 'Unauthorized' }), {
        status: 401,
        headers: { 'Content-Type': 'application/json' },
      })
      const sessionResponse = new Response(JSON.stringify({ id: 1 }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      })
      const fetchMock = vi.fn()
        .mockResolvedValueOnce(endpointResponse)
        .mockResolvedValueOnce(sessionResponse)
      globalThis.fetch = fetchMock as typeof fetch

      vi.resetModules()
      const dispatchEventSpy = vi.spyOn(window, 'dispatchEvent')
      const { apiClient } = await import('./api-client')
      apiClient.setToken('test-token')

      await expect(apiClient.get('/api/module/data')).rejects.toMatchObject({ statusCode: 401 })

      expect(fetchMock).toHaveBeenCalledTimes(2)
      expect(String(fetchMock.mock.calls[1]?.[0])).toContain('/api/auth/me')
      expect(localStorage.getItem('auth_token')).toBe('test-token')
      expect(dispatchEventSpy).not.toHaveBeenCalledWith(expect.objectContaining({ type: 'auth:unauthorized' }))
    })

    it('should validate an external session without calling the legacy auth endpoint', async () => {
      const endpointResponse = new Response(JSON.stringify({ message: 'Unauthorized' }), {
        status: 401,
        headers: { 'Content-Type': 'application/json' },
      })
      const fetchMock = vi.fn().mockResolvedValue(endpointResponse)
      globalThis.fetch = fetchMock as typeof fetch

      vi.resetModules()
      const dispatchEventSpy = vi.spyOn(window, 'dispatchEvent')
      const { apiClient } = await import('./api-client')
      const validateExternalSession = vi.fn().mockResolvedValue(true)
      apiClient.setToken('keycloak-token')
      apiClient.setExternalSessionValidator(validateExternalSession)

      await expect(apiClient.get('/api/module/data')).rejects.toMatchObject({ statusCode: 401 })

      expect(validateExternalSession).toHaveBeenCalledOnce()
      expect(fetchMock).toHaveBeenCalledOnce()
      expect(apiClient.getToken()).toBe('keycloak-token')
      expect(localStorage.getItem('auth_token')).toBeNull()
      expect(dispatchEventSpy).not.toHaveBeenCalledWith(
        expect.objectContaining({ type: 'auth:unauthorized' }),
      )
    })

    it('should retry once when external validation refreshes the bearer token', async () => {
      const unauthorized = new Response(JSON.stringify({ message: 'Unauthorized' }), {
        status: 401,
        headers: { 'Content-Type': 'application/json' },
      })
      const success = new Response(JSON.stringify({ data: 'ready' }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      })
      const fetchMock = vi.fn()
        .mockResolvedValueOnce(unauthorized)
        .mockResolvedValueOnce(success)
      globalThis.fetch = fetchMock as typeof fetch

      vi.resetModules()
      const { apiClient } = await import('./api-client')
      apiClient.setToken('expired-keycloak-token')
      apiClient.setExternalSessionValidator(async () => {
        apiClient.setToken('refreshed-keycloak-token')
        return true
      })

      await expect(apiClient.get('/api/module/data')).resolves.toEqual({ data: 'ready' })

      expect(fetchMock).toHaveBeenCalledTimes(2)
      expect(new Headers(fetchMock.mock.calls[1]?.[1]?.headers).get('Authorization'))
        .toBe('Bearer refreshed-keycloak-token')
      expect(localStorage.getItem('auth_token')).toBeNull()
    })

    it('should clear an invalid external session without calling local refresh endpoints', async () => {
      const endpointResponse = new Response(JSON.stringify({ message: 'Unauthorized' }), {
        status: 401,
        headers: { 'Content-Type': 'application/json' },
      })
      const fetchMock = vi.fn().mockResolvedValue(endpointResponse)
      globalThis.fetch = fetchMock as typeof fetch

      vi.resetModules()
      const dispatchEventSpy = vi.spyOn(window, 'dispatchEvent')
      const { apiClient } = await import('./api-client')
      apiClient.setToken('expired-keycloak-token')
      apiClient.setExternalSessionValidator(vi.fn().mockResolvedValue(false))

      await expect(apiClient.get('/api/module/data')).rejects.toMatchObject({ statusCode: 401 })

      expect(fetchMock).toHaveBeenCalledOnce()
      expect(localStorage.getItem('auth_token')).toBeNull()
      expect(dispatchEventSpy).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'auth:unauthorized' }),
      )
    })

    it('should retain an external session when its validity cannot be determined', async () => {
      const endpointResponse = new Response(JSON.stringify({ message: 'Unauthorized' }), {
        status: 401,
        headers: { 'Content-Type': 'application/json' },
      })
      const fetchMock = vi.fn().mockResolvedValue(endpointResponse)
      globalThis.fetch = fetchMock as typeof fetch

      vi.resetModules()
      const dispatchEventSpy = vi.spyOn(window, 'dispatchEvent')
      const { apiClient } = await import('./api-client')
      apiClient.setToken('keycloak-token')
      apiClient.setExternalSessionValidator(vi.fn().mockResolvedValue(null))

      await expect(apiClient.get('/api/module/data')).rejects.toMatchObject({ statusCode: 401 })

      expect(fetchMock).toHaveBeenCalledOnce()
      expect(apiClient.getToken()).toBe('keycloak-token')
      expect(localStorage.getItem('auth_token')).toBeNull()
      expect(dispatchEventSpy).not.toHaveBeenCalledWith(
        expect.objectContaining({ type: 'auth:unauthorized' }),
      )
    })

    it('should refresh an expired session and retry the module request once', async () => {
      const endpointUnauthorized = new Response(JSON.stringify({ detail: 'Unauthorized' }), { status: 401 })
      const sessionExpired = new Response(JSON.stringify({ detail: 'Unauthorized' }), { status: 401 })
      const refreshed = new Response(JSON.stringify({ access_token: 'refreshed-token' }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      })
      const endpointSuccess = new Response(JSON.stringify({ data: 'ready' }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      })
      const fetchMock = vi.fn()
        .mockResolvedValueOnce(endpointUnauthorized)
        .mockResolvedValueOnce(sessionExpired)
        .mockResolvedValueOnce(refreshed)
        .mockResolvedValueOnce(endpointSuccess)
      globalThis.fetch = fetchMock as typeof fetch

      vi.resetModules()
      const dispatchEventSpy = vi.spyOn(window, 'dispatchEvent')
      const { apiClient } = await import('./api-client')
      apiClient.setToken('expired-token')

      await expect(apiClient.get('/api/module/data')).resolves.toEqual({ data: 'ready' })

      expect(fetchMock).toHaveBeenCalledTimes(4)
      expect(String(fetchMock.mock.calls[2]?.[0])).toContain('/api/auth/refresh')
      expect(localStorage.getItem('auth_token')).toBe('refreshed-token')
      expect(dispatchEventSpy).not.toHaveBeenCalledWith(expect.objectContaining({ type: 'auth:unauthorized' }))
    })
  })
})
