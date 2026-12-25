/**
 * Germplasm capability — public boundary.
 *
 * Ownership: capabilities/germplasm
 *
 * Rule (§10): Cross-capability imports MUST go through this file:
 *   `import { germplasmManifest } from '@/capabilities/plant-breeding/germplasm'`
 * Deep imports into `.../ui/components/internal` or `.../data/...` are
 * forbidden and will be checked by architectural lint rules.
 *
 * Expose only what other capabilities or app composition need:
 *  - manifest
 *  - routes contribution
 *  - deliberately shared domain types (if any)
 *  - deliberately shared UI entry points (if any)
 *
 * Do NOT expose internal stores, hooks, or implementation details.
 */

// Manifest — app composition consumes this
export { germplasmManifest, germplasmCapabilityId } from './manifest';
export type { CapabilityManifest } from './manifest';

// Route contribution — app/routing composes this

// Domain types that are intentionally shared cross-capability.
// Most domain types remain internal to the capability; only export
// the minimal shared surface. Currently we share the canonical Germplasm
// identity for cross-capability linking (e.g., trials referencing germplasm).
export type { Germplasm } from './domain/types';

// Navigation contribution helper (optional)
export const germplasmNavigation = {
  label: 'Germplasm',
  icon: 'Sprout',
  route: '/germplasm',
} as const;
