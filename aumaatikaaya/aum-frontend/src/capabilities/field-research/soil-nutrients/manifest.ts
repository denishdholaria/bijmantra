export const soilNutrientsManifest = {
  id: 'soil-nutrients',
  title: 'Soil Nutrients',
  description: 'Soil health, tests, carbon, and nutrient management.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['field-research'],
  requiredPermissions: ['soil.read'],
  requiredDataScopes: ['organization', 'soil'],
  navigation: { label: 'Soil Nutrients', icon: 'Mountain', section: 'field-research', order: 71, landingRoute: '/soil-nutrients' },
  routes: ['/soil-nutrients', '/soil-nutrients/dashboard', '/soil-nutrients/soil-tests', '/soil-nutrients/soil-health', '/soil-nutrients/prescriptions', '/soil-nutrients/carbon'],
  ownerDomain: 'soil',
  lifecycle: 'active' as const,
};
