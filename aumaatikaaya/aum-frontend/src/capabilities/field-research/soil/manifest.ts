
/**
 * Soil capability manifest.
 */
export const soilManifest = {
  id: 'soil',
  title: 'Soil',
  description: 'Soil health, tests and nutrient management.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['field'],
  requiredPermissions: ['soil.read'],
  requiredDataScopes: ['organization', 'soil'],
  // Icon 'MoundShovel' (Lucide, requires lucide-react >= 1.91) — soil mound
  // with shovel. Distinct from every other first-level division.
  navigation: { label: 'Soil', icon: 'MoundShovel', section: 'field', order: 70, landingRoute: '/soil-analysis' },
  routes: ['/soil-analysis','/soil-health','/soil-tests'],
  ownerDomain: 'soil',
  lifecycle: 'active' as const,
};
