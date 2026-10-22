/**
 * Plant Breeding — composite top-level capability.
 * Ownership: capabilities/plant-breeding
 * Aggregates BrAPI-aligned sub-capabilities: germplasm, trials, phenotyping, genotyping, genomic-analysis.
 * Seed-bank remains peer major, not sub.
 */

export const plantBreedingManifest = {
  id: 'plant-breeding',
  title: 'Plant Breeding',
  description: 'BrAPI-aligned plant breeding: germplasm, trials, phenotyping, genotyping and genomic analysis.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: [],
  requiredPermissions: ['plant_breeding.read'],
  requiredDataScopes: ['organization'],
  navigation: {
    label: 'Plant Breeding',
    icon: 'Sprout',
    section: 'plant-breeding',
    order: 10,
    landingRoute: '/germplasm',
  },
  routes: [],
  ownerDomain: 'plant-breeding',
  lifecycle: 'active' as const,
  subCapabilities: ['germplasm', 'trials', 'phenotyping', 'genotyping', 'genomic-analysis', 'breeding-workflows'] as const,
};
