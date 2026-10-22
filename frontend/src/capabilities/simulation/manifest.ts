
/**
 * Simulation manifest.
 */
export const simulationManifest = {
  id: 'simulation',
  title: 'Simulation',
  description: 'Breeding simulation and biosimulation.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['breeding','genomics'],
  requiredPermissions: ['simulation.read'],
  requiredDataScopes: ['organization'],
  navigation: { label: 'Simulation', icon: 'FlaskConical', section: 'breeding', order: 55, landingRoute: '/breeding-simulator' },
  routes: ['/breeding-simulator','/biosimulation'],
  ownerDomain: 'simulation',
  lifecycle: 'planned' as const,
};
