import { ErrorResponse, UserManager, WebStorageStateStore } from "oidc-client-ts";

import {
  AUTH_PROVIDER,
  ZITADEL_CLIENT_ID,
  ZITADEL_DEFAULT_ORG_ID,
  ZITADEL_ISSUER,
  ZITADEL_PROJECT_ID,
} from "@/config";

export interface ZitadelAuthSession {
  authenticated: boolean;
  token: string | null;
}

type TokenListener = (token: string | null) => void;

let manager: UserManager | null = null;
let initPromise: Promise<ZitadelAuthSession> | null = null;
let refreshInterval: number | null = null;
let refreshInFlight: Promise<boolean | null> | null = null;
const REFRESH_BEFORE_EXPIRY_SECONDS = 60;
// Identity token from the last completed authorization. It is not an access
// token and grants no API access; it exists so switching organization can
// re-authorize silently instead of asking for the password again.
let lastIdToken: string | null = null;
// Last login name seen in a completed sign-in. Passed back as `login_hint` so a
// returning user skips the username step instead of retyping it.
let lastLoginName: string | null = null;
const tokenListeners = new Set<TokenListener>();

/**
 * An organisation the signed-in user belongs to, as proven by the token.
 *
 * Derived from the provider's roles claim, which maps each role to the
 * organisation it was granted in. The organisation id is the same value the
 * gateway treats as the tenant, so this is the only trustworthy source for an
 * organisation list: never ask the client who it wants to be.
 */
export interface ZitadelMembership {
  orgId: string;
  domain: string;
  roles: string[];
}

/** Claim carrying role -> { organizationId: domain }. */
const ROLES_CLAIM = "urn:zitadel:iam:org:project:roles";
/** Flat active-organisation claim the Rust wall reads as the tenant. */
export const TENANT_CLAIM = "urn:zitadel:iam:org:id";

type JwtClaims = Record<string, unknown>;

/** Decode a JWT payload without verifying it; safe for display, never for authority. */
function decodeJwtPayload(token: string): JwtClaims | null {
  const payload = token.split('.')[1];
  if (!payload) {
    return null;
  }
  try {
    const normalized = payload.replace(/-/g, '+').replace(/_/g, '/');
    const padded = normalized.padEnd(normalized.length + ((4 - (normalized.length % 4)) % 4), '=');
    return JSON.parse(atob(padded)) as JwtClaims;
  } catch {
    return null;
  }
}

/** The organisation this token is scoped to, or null when it carries no tenant. */
export function activeOrgFromToken(token: string | null | undefined): string | null {
  if (!token) {
    return null;
  }
  const claims = decodeJwtPayload(token);
  const tenant = claims?.[TENANT_CLAIM];
  return typeof tenant === 'string' && tenant.trim() !== '' ? tenant : null;
}

/**
 * Every organisation the token proves membership of.
 *
 * A token issued without an organisation scope carries roles for all of them
 * and no tenant. That token is deliberately useless to the API: the gateway
 * denies a missing tenant claim. It exists only to answer this question.
 */
export function membershipsFromToken(token: string | null | undefined): ZitadelMembership[] {
  if (!token) {
    return [];
  }
  const claims = decodeJwtPayload(token);
  const roles = claims?.[ROLES_CLAIM];
  if (!roles || typeof roles !== 'object' || Array.isArray(roles)) {
    return [];
  }

  const byOrg = new Map<string, ZitadelMembership>();
  for (const [role, orgs] of Object.entries(roles as Record<string, unknown>)) {
    if (!orgs || typeof orgs !== 'object' || Array.isArray(orgs)) {
      continue;
    }
    for (const [orgId, domain] of Object.entries(orgs as Record<string, unknown>)) {
      if (typeof domain !== 'string') {
        continue;
      }
      const existing = byOrg.get(orgId);
      if (existing) {
        if (!existing.roles.includes(role)) {
          existing.roles.push(role);
        }
      } else {
        byOrg.set(orgId, { orgId, domain, roles: [role] });
      }
    }
  }
  return [...byOrg.values()].sort((a, b) => a.domain.localeCompare(b.domain));
}

export function isZitadelAuthEnabled() {
  return AUTH_PROVIDER === "zitadel";
}

/**
 * Organization Zitadel scopes for login. One active org per token.
 *
 * `urn:zitadel:iam:org:id:<org>` is the flat tenant claim the Rust wall reads.
 * Without an org id the scope is omitted: Zitadel then emits roles but no
 * active-org claim, and the gateway denies every request (fail-closed).
 */
export function zitadelOrgScope(orgId?: string) {
  const base = ["openid", "profile", "email", "offline_access"];
  if (ZITADEL_PROJECT_ID) {
    base.push(`urn:zitadel:iam:org:project:id:${ZITADEL_PROJECT_ID}:aud`);
  }
  base.push("urn:zitadel:iam:org:project:roles");
  if (orgId) {
    base.push(`urn:zitadel:iam:org:id:${orgId}`);
  }
  return base.join(" ");
}

export function subscribeZitadelToken(listener: TokenListener) {
  tokenListeners.add(listener);
  return () => tokenListeners.delete(listener);
}

function emitToken(token: string | null) {
  for (const listener of tokenListeners) {
    listener(token);
  }
}

function browserOrigin() {
  if (typeof window === "undefined") {
    return "";
  }

  return window.location.origin;
}

function getOrCreateManager() {
  if (manager) {
    return manager;
  }

  manager = new UserManager({
    authority: ZITADEL_ISSUER,
    client_id: ZITADEL_CLIENT_ID,
    redirect_uri: `${browserOrigin()}/auth/callback`,
    post_logout_redirect_uri: `${browserOrigin()}/login`,
    response_type: "code",
    scope: zitadelOrgScope(ZITADEL_DEFAULT_ORG_ID),
    userStore: new WebStorageStateStore({ store: window.sessionStorage }),
    automaticSilentRenew: false,
    accessTokenExpiringNotificationTimeInSeconds: REFRESH_BEFORE_EXPIRY_SECONDS,
    loadUserInfo: false,
  });

  manager.events.addAccessTokenExpiring(tryRefresh);
  manager.events.addAccessTokenExpired(tryRefresh);
  manager.events.addUserSignedOut(() => {
    emitToken(null);
  });

  return manager;
}

function clearRefreshInterval() {
  if (refreshInterval !== null) {
    window.clearInterval(refreshInterval);
    refreshInterval = null;
  }
}

function startRefreshInterval() {
  if (typeof window === "undefined" || refreshInterval !== null) {
    return;
  }

  refreshInterval = window.setInterval(tryRefresh, 30_000);
}

function tryRefresh() {
  void refreshZitadelToken().catch(() => {
    console.warn("Unable to check the ZITADEL session for renewal.");
  });
}

async function currentToken(): Promise<string | null> {
  const client = getOrCreateManager();
  let user = await client.getUser();
  if (user?.expired && user.refresh_token && await refreshZitadelToken()) {
    user = await client.getUser();
  }
  if (!user || user.expired) {
    return null;
  }
  return user.access_token;
}

export async function initializeZitadelAuth(): Promise<ZitadelAuthSession> {
  if (!isZitadelAuthEnabled()) {
    return { authenticated: false, token: null };
  }

  if (initPromise) {
    return initPromise;
  }

  initPromise = (async () => {
    try {
      const token = await currentToken();
      if (!token) {
        emitToken(null);
        return { authenticated: false, token: null };
      }
      startRefreshInterval();
      emitToken(token);
      return { authenticated: true, token };
    } catch {
      initPromise = null;
      clearRefreshInterval();
      emitToken(null);
      throw new Error("Zitadel session initialization failed");
    }
  })();

  return initPromise;
}

/** Start login; pass orgId to switch the active organization (new token). */
export async function loginWithZitadel(orgId?: string, redirectUri?: string) {
  if (!isZitadelAuthEnabled()) {
    return;
  }

  const org = orgId ?? ZITADEL_DEFAULT_ORG_ID;
  await getOrCreateManager().signinRedirect({
    redirect_uri: redirectUri ?? `${browserOrigin()}/auth/callback`,
    scope: zitadelOrgScope(org || undefined),
    // Silent re-authorization when a previous sign-in is still valid; the
    // provider falls back to asking for credentials if it is not. Passed as an
    // extra authorize parameter because the typed args do not expose it.
    ...(lastIdToken ? { extraQueryParams: { id_token_hint: lastIdToken } } : {}),
    // A returning user skips the username step.
    ...(lastLoginName ? { login_hint: lastLoginName } : {}),
  });
}

/** Complete login on the /auth/callback route. */
export async function completeZitadelLogin(): Promise<ZitadelAuthSession> {
  const user = await getOrCreateManager().signinRedirectCallback();
  lastIdToken = user?.id_token ?? null;
  const token = user?.access_token ?? null;
  if (!token) {
    emitToken(null);
    return { authenticated: false, token: null };
  }
  startRefreshInterval();
  emitToken(token);
  return { authenticated: true, token };
}

/**
 * Throw away a token that carries no organization.
 *
 * Such a token is only useful for discovering memberships: every API call made
 * with it is denied, and an authenticated-looking session holding it would make
 * background sync fire doomed requests. It is removed before any caller can
 * treat the session as usable.
 */
export async function discardUnscopedSession(): Promise<void> {
  const client = manager;
  clearRefreshInterval();
  initPromise = null;
  if (client) {
    await client.removeUser().catch((error) => {
      console.error('Zitadel removeUser failed:', error);
    });
  }
  emitToken(null);
}

export async function logoutFromZitadel(postLogoutUri?: string) {
  if (!isZitadelAuthEnabled()) {
    return;
  }

  clearRefreshInterval();
  initPromise = null;
  try {
    await getOrCreateManager().signoutRedirect({
      post_logout_redirect_uri: postLogoutUri ?? `${browserOrigin()}/login`,
    });
  } finally {
    emitToken(null);
  }
}

export async function refreshZitadelToken(): Promise<boolean | null> {
  const client = manager;
  if (!client) {
    return false;
  }

  if (refreshInFlight) {
    return refreshInFlight;
  }

  refreshInFlight = (async () => {
    const stored = await client.getUser();
    if (stored && !stored.expired && (stored.expires_in ?? Infinity) > REFRESH_BEFORE_EXPIRY_SECONDS) {
      return true;
    }

    if (stored?.refresh_token) {
      try {
        // ZITADEL retains the original grant when scope is omitted. Replaying
        // the scope string from its token response can produce invalid_scope.
        const renewed = await client.signinSilent({ extraTokenParams: { scope: undefined } });
        if (renewed?.access_token) {
          lastIdToken = renewed.id_token ?? lastIdToken;
          emitToken(renewed.access_token);
          return true;
        }
      } catch (error) {
        if (!(error instanceof ErrorResponse && error.error === "invalid_grant")) {
          // A temporary provider error doesn't invalidate a usable token.
          console.warn("ZITADEL token renewal failed. The session can retry.");
          return stored.expired ? null : true;
        }
      }
    } else if (stored && !stored.expired) {
      return true;
    }

    await client.removeUser();
    clearRefreshInterval();
    initPromise = null;
    emitToken(null);
    return false;
  })().finally(() => {
    refreshInFlight = null;
  });

  return refreshInFlight;
}

export async function validateZitadelSession(): Promise<boolean | null> {
  if (!manager) {
    return null;
  }

  try {
    const user = await manager.getUser();
    if (!user) {
      return false;
    }
    if (user.expired) {
      return refreshZitadelToken();
    }
    return true;
  } catch {
    return null;
  }
}

export function clearZitadelSession() {
  clearRefreshInterval();
  initPromise = null;
  void manager?.removeUser();
  emitToken(null);
}
