/**
 * Platform transport auth-sync tests.
 *
 * Proves the decoupling invariant: the platform-owned canonical transport
 * follows the auth store token lifecycle (login / logout / rotation)
 * without capability data services depending on the legacy `apiClient`
 * service registry.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiClientCore } from '@/lib/api/core/client';
import { useAuthStore } from '@/platform/auth/auth';
import {
  attachAuthTransportSync,
  platformTransport,
} from '@/platform/auth/transport';
import { agronomyApi } from '@/capabilities/field-research/field/data/agronomyClient';

function stubJsonFetch(payload: unknown, status = 200): void {
  vi.stubGlobal(
    'fetch',
    vi.fn(async () =>
      new Response(JSON.stringify(payload), {
        status,
        headers: { 'Content-Type': 'application/json' },
      }),
    ),
  );
}

describe('platformTransport auth sync', () => {
  let detach: (() => void) | null = null;

  beforeEach(() => {
    window.localStorage.clear();
    vi.unstubAllGlobals();
    useAuthStore.setState({
      user: null,
      token: null,
      isAuthenticated: false,
      isLoading: false,
      error: null,
    });
    platformTransport.setToken(null);
    detach = attachAuthTransportSync();
  });

  afterEach(() => {
    detach?.();
    detach = null;
    vi.unstubAllGlobals();
    vi.clearAllMocks();
  });

  it('is a canonical ApiClientCore instance independent of the legacy singleton', () => {
    expect(platformTransport).toBeInstanceOf(ApiClientCore);
    // The legacy registry singleton subclasses the core under its own name;
    // the platform transport must be a direct canonical instance.
    expect(platformTransport.constructor.name).toBe('ApiClientCore');
  });

  it('receives the login token', () => {
    useAuthStore.setState({ token: 'login-token', isAuthenticated: true });
    expect(platformTransport.getToken()).toBe('login-token');
  });

  it('clears the token on logout', () => {
    useAuthStore.setState({ token: 'login-token', isAuthenticated: true });
    expect(platformTransport.getToken()).toBe('login-token');
    useAuthStore.setState({ token: null, isAuthenticated: false });
    expect(platformTransport.getToken()).toBeNull();
  });

  it('follows token rotation', () => {
    useAuthStore.setState({ token: 'token-A', isAuthenticated: true });
    useAuthStore.setState({ token: 'token-B', isAuthenticated: true });
    expect(platformTransport.getToken()).toBe('token-B');
  });

  it('sends the current credential on Agronomy requests without apiClient', async () => {
    useAuthStore.setState({ token: 'agronomy-token', isAuthenticated: true });
    stubJsonFetch([{ id: 1, name: 'Wheat', created_at: '', updated_at: '' }]);

    const crops = await agronomyApi.getCrops();

    expect(crops).toHaveLength(1);
    expect(vi.mocked(fetch)).toHaveBeenCalledTimes(1);
    const [url, init] = vi.mocked(fetch).mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/v2/agronomy/crops');
    // withTraceHeaders() materialises headers as a Headers instance.
    const headers = new Headers(init.headers);
    expect(headers.get('authorization')).toBe('Bearer agronomy-token');
  });

  it('sends no credential after logout', async () => {
    useAuthStore.setState({ token: 'agronomy-token', isAuthenticated: true });
    useAuthStore.setState({ token: null, isAuthenticated: false });
    stubJsonFetch([]);

    await agronomyApi.getCrops();

    const [, init] = vi.mocked(fetch).mock.calls[0] as [string, RequestInit];
    const headers = new Headers(init.headers);
    expect(headers.get('authorization')).toBeNull();
  });
});
