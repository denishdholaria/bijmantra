
/**
 * Commercial manifest.
 */
export const commercialManifest = {
  id: 'commercial',
  title: 'Commercial',
  description: 'DUS testing, licensing and market.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['breeding'],
  requiredPermissions: ['commercial.read'],
  requiredDataScopes: ['organization'],
  navigation: { label: 'Commercial', icon: 'BadgeDollarSign', section: 'operations', order: 85, landingRoute: '/commercial/dashboard' },
  routes: ['/commercial/*'],
  ownerDomain: 'commercial',
  lifecycle: 'planned' as const,
};
