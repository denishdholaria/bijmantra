/**
 * Crop Protection capability manifest — R3-A (authorized 2026-08-29).
 * Ownership: field-research (sub-capability).
 * Owning domain: crop protection (pest, disease resistance, abiotic stress).
 * Data services it consumes live in other capabilities (breeding-workflows)
 * and do NOT transfer ownership of those services (ADR: service import != ownership).
 */
export const cropProtectionManifest = {
  id: 'crop-protection',
  title: 'Crop Protection',
  description: 'Pest monitoring, disease atlas/resistance, and abiotic stress.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['field-research'],
  requiredPermissions: ['field_research.read'],
  requiredDataScopes: ['organization'],
  navigation: {
    label: 'Crop Protection',
    icon: 'Shield',
    section: 'field-research',
    order: 71,
    landingRoute: '/pest-monitor',
  },
  routes: ['/pest-monitor', '/disease-atlas', '/disease-resistance', '/abiotic-stress'],
  ownerDomain: 'field-research/crop-protection',
  lifecycle: 'active' as const,
};
