/**
 * Platform-owned canonical HTTP transport.
 *
 * Ownership: platform/auth
 *
 * A single shared `ApiClientCore` instance for capability-owned data
 * services, independent of the legacy `apiClient` service-registry
 * singleton in `@/lib/api-client`.
 *
 * Authentication stays owned by the auth store (`./auth`). This module only
 * mirrors the store's token lifecycle onto the shared instance — it is not
 * a second token store and not a second auth context:
 * - construction reads the persisted local token (same source the legacy
 *   singleton uses);
 * - `attachAuthTransportSync()` subscribes to the store's token and pushes
 *   every login / logout / refresh / rotation change;
 * - in Keycloak builds the external session validator is mirrored so 401
 *   recovery behaves like the legacy singleton.
 *
 * Capability data services keep `constructor(client: ApiClientCore)` and
 * receive this instance from composition instead of reaching into
 * `@/lib/api-client`.
 */
import { ApiClientCore } from '@/lib/api/core/client';
import { useAuthStore } from '@/platform/auth/auth';
import {
  isKeycloakAuthEnabled,
  validateKeycloakSession,
} from '@/platform/auth/keycloak-auth';

export const platformTransport = new ApiClientCore();

let detachAuthTransportSync: (() => void) | null = null;

/**
 * Mirror the auth store token lifecycle onto `platformTransport`.
 * Idempotent; returns an unsubscribe function. Called once at app startup
 * (see `src/main.tsx`).
 */
export function attachAuthTransportSync(): () => void {
  if (isKeycloakAuthEnabled()) {
    platformTransport.setExternalSessionValidator(validateKeycloakSession);
  } else {
    platformTransport.setExternalSessionValidator(null);
  }

  // Deterministic starting point: the store is the token owner of record.
  // Note: this store has no selector-subscribe middleware, so the
  // subscription below uses the plain whole-store form and diffs the token
  // itself.
  let lastSeenToken: string | null | undefined;
  const push = (token: string | null): void => {
    if (token !== lastSeenToken) {
      lastSeenToken = token;
      platformTransport.setToken(token);
    }
  };

  push(useAuthStore.getState().token ?? null);

  if (!detachAuthTransportSync) {
    detachAuthTransportSync = useAuthStore.subscribe((state) => {
      push(state.token ?? null);
    });
  }

  return () => {
    detachAuthTransportSync?.();
    detachAuthTransportSync = null;
  };
}
