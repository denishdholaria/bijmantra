/**
 * Platform-owned accessor for the signed-in identity token.
 *
 * Ownership: platform/auth
 *
 * The auth store remains the token owner of record; this is a leaf-level mirror
 * that only the store writes. It exists so capability data modules can
 * authorize a request without importing the store (and, through it, the whole
 * auth and API-client graph) and without holding a subscription to one
 * identity provider's token bus while another provider is the enabled one.
 *
 * Consumers read the token at request time, never at import time: a module
 * that mounts after sign-in must not be left unauthorized, and a token rotated
 * after mount must not be served stale.
 */
export type AuthTokenListener = (token: string | null) => void;

let currentToken: string | null = null;
const listeners = new Set<AuthTokenListener>();

/** Publish a token change. Only the auth store calls this. */
export function publishAuthToken(token: string | null): void {
  if (token === currentToken) return;
  currentToken = token;
  for (const listener of [...listeners]) listener(token);
}

/** Subscribe to token changes; the listener fires immediately with the current token. */
export function subscribeAuthToken(listener: AuthTokenListener): () => void {
  listeners.add(listener);
  listener(currentToken);
  return () => {
    listeners.delete(listener);
  };
}

/** `Authorization` header value for the current session, or undefined if signed out. */
export function authBearerHeader(): string | undefined {
  return currentToken ? `Bearer ${currentToken}` : undefined;
}
