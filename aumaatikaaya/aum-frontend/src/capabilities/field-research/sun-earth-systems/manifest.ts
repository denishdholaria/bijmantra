export const sunEarthSystemsManifest = {
  id: 'sun-earth-systems',
  title: 'Sun-Earth Systems',
  description: 'Solar radiation, magnetic field monitoring, and space weather.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['field-research'],
  requiredPermissions: ['field_research.read'],
  requiredDataScopes: ['organization'],
  navigation: { label: 'Sun-Earth Systems', icon: 'Sun', section: 'field-research', order: 79, landingRoute: '/sun-earth-systems' },
  routes: ['/sun-earth-systems', '/sun-earth-systems/dashboard', '/sun-earth-systems/solar-activity', '/sun-earth-systems/photoperiod', '/sun-earth-systems/uv-index'],
  ownerDomain: 'sun-earth-systems',
  lifecycle: 'active' as const,
};
