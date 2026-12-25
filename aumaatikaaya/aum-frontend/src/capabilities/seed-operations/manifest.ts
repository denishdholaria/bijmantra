
/**
 * Seed Operations manifest.
 */
export const seedOperationsManifest = {
  id: 'seed-operations',
  title: 'Seed Operations',
  description: 'Commercial seed processing, dispatch and warehouse.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['seed-bank'],
  requiredPermissions: ['seed_ops.read'],
  requiredDataScopes: ['organization','seed_lot'],
  navigation: { label: 'Seed Operations', icon: 'Package', section: 'operations', order: 80, landingRoute: '/seed-operations/dashboard' },
  routes: ['/seed-operations', '/seed-operations/*'],
  ownerDomain: 'seed-operations',
  lifecycle: 'active' as const,
};
