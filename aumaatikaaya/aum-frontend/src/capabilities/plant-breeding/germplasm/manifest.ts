/**
 * Germplasm capability manifest — public declaration of contribution.
 *
 * Ownership: capabilities/germplasm
 * This is the capability's external contract. It describes identity,
 * routing, navigation, permissions and dependencies without exposing
 * internals. The composition layer consumes this to decide enablement,
 * mounting and navigation.
 */

export interface CapabilityManifest {
  id: string;
  title: string;
  description: string;
  version: string;
  enabledByDefault: boolean;
  // Declared dependency on other capability ids (public boundaries only)
  dependencies: string[];
  // Permission required to see/use the capability (platform/auth evaluates)
  requiredPermissions: string[];
  requiredDataScopes: string[];
  // Navigation contribution — consumed by app/shell
  navigation: {
    label: string;
    icon: string;
    section: string;
    order: number;
    landingRoute: string;
  };
  // Owned routes — consumed by app/routing
  routes: string[];
  // Capability's dominion owner (mirrors backend cell ownership concept)
  ownerDomain: string;
  lifecycle: 'active' | 'planned' | 'proposed';
}

export const germplasmManifest: CapabilityManifest = {
  id: 'germplasm',
  title: 'Germplasm',
  description: 'Accession passport, germplasm search, collections and comparison. Core genetic material management.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: [],
  requiredPermissions: ['germplasm.read'],
  requiredDataScopes: ['organization', 'accession'],
  navigation: {
    label: 'Germplasm',
    icon: 'Sprout',
    section: 'breeding',
    order: 10,
    landingRoute: '/germplasm',
  },
  routes: [
    '/germplasm',
    '/germplasm/new',
    '/germplasm/:germplasmDbId',
    '/germplasm/:germplasmDbId/edit',
    '/germplasm-comparison',
    '/germplasm-passport',
    '/germplasm-search',
    '/germplasm-collection',
  ],
  ownerDomain: 'germplasm',
  lifecycle: 'active',
};

// Aligns with platform capability-registry contract used by CapabilityProtectedRoute.
// Keep this id in sync with backend capabilityManifests entry:
//   `germplasm_global_seed_registry.accession_passport` declares frontendRoutes
//   covering `/germplasm*`, `/germplasm-passport`, `/germplasm-search`.
export const germplasmCapabilityId = 'germplasm_global_seed_registry.accession_passport';
