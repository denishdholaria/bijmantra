export const waterIrrigationManifest = {
  id: 'water-irrigation',
  title: 'Water & Irrigation',
  description: 'Irrigation planning, water balance, and moisture monitoring.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['field-research'],
  requiredPermissions: ['field.read'],
  requiredDataScopes: ['organization', 'field'],
  navigation: { label: 'Water & Irrigation', icon: 'Droplets', section: 'field-research', order: 72, landingRoute: '/water-irrigation' },
  routes: ['/water-irrigation', '/water-irrigation/dashboard', '/water-irrigation/schedules', '/water-irrigation/balance', '/water-irrigation/moisture'],
  ownerDomain: 'water-irrigation',
  lifecycle: 'active' as const,
};
