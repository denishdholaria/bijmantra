/**
 * Field Research — composite top-level
 * Aggregates field operations, soil, trials (field trials) etc.
 */

export const fieldResearchManifest = {
  id: 'field-research',
  title: 'Field Research',
  description: 'Field operations, soil, and agronomy.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: [],
  requiredPermissions: ['field_research.read'],
  requiredDataScopes: ['organization'],
  navigation: { label: 'Field Research', icon: 'Map', section: 'field-research', order: 20, landingRoute: '/field-map' },
  routes: [],
  ownerDomain: 'field-research',
  lifecycle: 'active' as const,
  subCapabilities: ['field', 'soil', 'crop-protection', 'crop-intelligence', 'sensor-networks'] as const,
};
