/**
 * Seasonal Intelligence — the time-centred view across agricultural systems.
 *
 * Ownership:
 * - This capability owns the instrument's explanatory composition and its
 *   user-facing seasonal reasoning workflow.
 * - It does not own weather, crop, pest, astronomical, soil, trial, or yield
 *   data. Those remain owned by their source capabilities and are consumed
 *   through declared public contracts.
 * - This first slice is an explicitly labelled interactive concept using
 *   illustrative values. It is not an agronomic recommendation engine.
 */
export const seasonalIntelligenceManifest = {
  id: 'seasonal-intelligence',
  title: 'Seasonal Intelligence',
  description:
    'Explore how celestial cycles, seasonal timing, crop development, environmental pressures, and agricultural outcomes interact through time.',
  version: '0.1.0',
  enabledByDefault: true,
  dependencies: ['field-research', 'crop-intelligence'],
  requiredPermissions: ['field_research.read'],
  requiredDataScopes: ['organization'],
  navigation: {
    label: 'Seasonal Intelligence',
    icon: 'Orbit',
    section: 'field-research',
    order: 78,
    landingRoute: '/seasonal-intelligence',
  },
  routes: ['/seasonal-intelligence'],
  ownerDomain: 'seasonal-intelligence',
  lifecycle: 'experimental' as const,
} as const;
