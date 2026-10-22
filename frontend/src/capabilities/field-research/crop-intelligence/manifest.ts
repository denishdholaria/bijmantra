/**
 * Crop Intelligence capability manifest — R3-A (authorized 2026-08-29).
 * Ownership: field-research (sub-capability).
 * Owning domain: crop intelligence (crop health, yield prediction, fertilizer).
 * Data services it consumes live in other capabilities (breeding-workflows, ai, field)
 * and do NOT transfer ownership of those services.
 */
export const cropIntelligenceManifest = {
  id: 'crop-intelligence',
  title: 'Crop Intelligence',
  description: 'Crop health, yield prediction, and fertilizer intelligence.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['field-research'],
  requiredPermissions: ['field_research.read'],
  requiredDataScopes: ['organization'],
  navigation: {
    label: 'Crop Intelligence',
    icon: 'Brain',
    section: 'field-research',
    order: 72,
    landingRoute: '/crop-health',
  },
  routes: ['/crop-health', '/yield-predictor', '/fertilizer'],
  ownerDomain: 'field-research/crop-intelligence',
  lifecycle: 'active' as const,
};
