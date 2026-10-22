/**
 * Genotyping — BrAPI-Genotyping sub-capability under plant-breeding
 * Ownership: capabilities/plant-breeding/genotyping
 */

export const genotypingManifest = {
  id: 'genotyping',
  title: 'Genotyping',
  description: 'BrAPI Genotyping: Samples, Markers, Variants, References, GenomeMaps.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['plant-breeding'],
  requiredPermissions: ['genotyping.read'],
  requiredDataScopes: ['organization', 'genotype'],
  navigation: { label: 'Genotyping', icon: 'Dna', section: 'plant-breeding', order: 12, landingRoute: '/samples' },
  routes: ['/samples','/variants','/genomemaps'],
  ownerDomain: 'genotyping',
  lifecycle: 'active' as const,
};
