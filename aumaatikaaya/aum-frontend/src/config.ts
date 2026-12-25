/**
 * Centralized Application Configuration
 *
 * All environment variable reads are centralized here.
 * No other file should read `import.meta.env.*` directly.
 *
 * To add a new config value:
 *   1. Add the env var to `.env` / `.env.local`
 *   2. Add it to this file
 *   3. Import from `@/config` in your module
 */

// ────────────────────────────────────────────────────────────
// API & Network
// ────────────────────────────────────────────────────────────

/** Backend API base URL (no trailing slash). */
export const API_URL: string =
  import.meta.env.VITE_API_URL ||
  import.meta.env.VITE_API_BASE_URL ||
  (import.meta.env.DEV ? "" : "http://localhost:8000");

/** WebSocket / Socket.IO endpoint. */
export const SOCKET_URL: string = import.meta.env.VITE_SOCKET_URL || API_URL;

// ────────────────────────────────────────────────────────────
// Push Notifications
// ────────────────────────────────────────────────────────────

/** VAPID public key for Web Push subscriptions. */
export const VAPID_PUBLIC_KEY: string =
  import.meta.env.VITE_VAPID_PUBLIC_KEY || "";

// ────────────────────────────────────────────────────────────
// Observability
// ────────────────────────────────────────────────────────────

/** PostHog analytics API key. */
export const POSTHOG_API_KEY: string =
  import.meta.env.VITE_POSTHOG_API_KEY || "";

/** PostHog analytics host. */
export const POSTHOG_HOST: string =
  import.meta.env.VITE_POSTHOG_HOST || "https://app.posthog.com";

/** Sentry DSN for error reporting. */
export const SENTRY_DSN: string = import.meta.env.VITE_SENTRY_DSN || "";

/** Application version string. */
export const APP_VERSION: string = import.meta.env.VITE_APP_VERSION || "0.1.0";

/** Minimum log level (DEBUG, INFO, WARN, ERROR). */
export const LOG_LEVEL: string = import.meta.env.VITE_LOG_LEVEL || "INFO";

// ────────────────────────────────────────────────────────────
// Build Mode
// ────────────────────────────────────────────────────────────

/** True in development mode. */
export const IS_DEV: boolean = import.meta.env.DEV;

export function devIdentityHeaders(): Record<string, string> {
  if (!IS_DEV) return {};
  const tenant = import.meta.env.VITE_DEV_TENANT_ID as string | undefined;
  const actor = import.meta.env.VITE_DEV_ACTOR_ID as string | undefined;
  if (tenant && actor) return { 'x-tenant-id': tenant, 'x-actor-id': actor };
  return {};
}

/** True in production mode. */
export const IS_PROD: boolean = import.meta.env.PROD;

/** Current Vite mode string (e.g. 'development', 'production'). */
export const MODE: string = import.meta.env.MODE;

/** Public application base URL used for static asset resolution. */
export const APP_BASE_URL: string = import.meta.env.BASE_URL;

// ────────────────────────────────────────────────────────────
// Authentication
// ────────────────────────────────────────────────────────────

export type AuthProvider = "local" | "keycloak" | "zitadel";

const requestedAuthProvider = (import.meta.env.VITE_AUTH_PROVIDER || "").toLowerCase();

/** Active browser authentication provider. */
export const AUTH_PROVIDER: AuthProvider =
  requestedAuthProvider === "zitadel" || import.meta.env.VITE_ZITADEL_ENABLED === "true"
    ? "zitadel"
    : requestedAuthProvider === "keycloak" || import.meta.env.VITE_KEYCLOAK_ENABLED === "true"
      ? "keycloak"
      : "local";

/** Whether the legacy local password form should be visible in the browser. */
export const LOCAL_PASSWORD_LOGIN_ENABLED: boolean =
  AUTH_PROVIDER === "local" || import.meta.env.VITE_LOCAL_PASSWORD_LOGIN_ENABLED === "true";

/** External (IdP) provider in use, if any. */
export const EXTERNAL_AUTH_PROVIDER: AuthProvider =
  AUTH_PROVIDER === "local" ? "local" : AUTH_PROVIDER;

/** Keycloak base URL, without realm path. */
export const KEYCLOAK_URL: string = import.meta.env.VITE_KEYCLOAK_URL || "http://localhost:8084";

/** Keycloak realm used by BijMantra. */
export const KEYCLOAK_REALM: string = import.meta.env.VITE_KEYCLOAK_REALM || "bijmantra";

/** Public SPA client configured for authorization code + PKCE. */
export const KEYCLOAK_CLIENT_ID: string =
  import.meta.env.VITE_KEYCLOAK_CLIENT_ID || "bijmantra-web";

/** Zitadel issuer (external domain), without trailing path. */
export const ZITADEL_ISSUER: string =
  import.meta.env.VITE_ZITADEL_ISSUER || "http://localhost:18080";

/** Zitadel public SPA client for authorization code + PKCE. */
export const ZITADEL_CLIENT_ID: string =
  import.meta.env.VITE_ZITADEL_CLIENT_ID || "bijmantra-web";

/** Zitadel project id used as token audience. Empty disables project scopes. */
export const ZITADEL_PROJECT_ID: string =
  import.meta.env.VITE_ZITADEL_PROJECT_ID || "";

/**
 * Zitadel org id requested as the active organization at login.
 *
 * The org scope is what makes the token carry exactly one tenant claim. When
 * absent the token has roles but no tenant, and the Rust wall denies by design.
 * Pre-provisioned orgs (B2B signup) set this per deployment; per-user org
 * selection should resolve the id before login instead of hardcoding it.
 */
export const ZITADEL_DEFAULT_ORG_ID: string =
  import.meta.env.VITE_ZITADEL_ORG_ID || "";

// ────────────────────────────────────────────────────────────
// Feature Flags
// ────────────────────────────────────────────────────────────

/** Centralized feature-flag environment overrides keyed by FeatureFlag enum names. */
export const FEATURE_FLAG_ENV_OVERRIDES: Record<string, string | undefined> = {
  AI_FEATURES_ENABLED: import.meta.env.VITE_AI_FEATURES_ENABLED,
  OFFLINE_SYNC_ENABLED: import.meta.env.VITE_OFFLINE_SYNC_ENABLED,
  WASM_COMPUTE_ENABLED: import.meta.env.VITE_WASM_COMPUTE_ENABLED,
  EARTH_SYSTEMS_ENABLED: import.meta.env.VITE_EARTH_SYSTEMS_ENABLED,
  SEED_BANK_ENABLED: import.meta.env.VITE_SEED_BANK_ENABLED,
  COMMERCIAL_ENABLED: import.meta.env.VITE_COMMERCIAL_ENABLED,
  SENSOR_NETWORKS_ENABLED: import.meta.env.VITE_SENSOR_NETWORKS_ENABLED,
  SUN_EARTH_SYSTEMS_ENABLED: import.meta.env.VITE_SUN_EARTH_SYSTEMS_ENABLED,
  SPACE_RESEARCH_ENABLED: import.meta.env.VITE_SPACE_RESEARCH_ENABLED,
};
