/**
 * App bootstrap — initialization that must run before rendering.
 * Ownership: app/bootstrap
 * Mirrors previous main.tsx initialization (Sentry, tracing, SW).
 */

import { initSentry } from '@/shared/lib/sentry';
import { installFetchTracing } from '@/shared/lib/tracing/http';

export function bootstrapApp() {
  initSentry();
  installFetchTracing();
}
