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
  dependencies: ['plant-breeding', 'seed-bank'],
  requiredPermissions: ['genotyping.read'],
  requiredDataScopes: ['organization', 'genotype'],
  // Icon 'CaseSensitive' (Lucide "Aa" case glyph) — legible at rail size and
  // distinct from Genomics' 'Dna' helix, so the two divisions do not repeat
  // the same glyph in icon-only surfaces. (Replaces the custom AGTC letters.)
  navigation: { label: 'Genotyping', icon: 'CaseSensitive', section: 'plant-breeding', order: 12, landingRoute: '/samples' },
  routes: ['/samples','/variants','/genomemaps'],
  ownerDomain: 'genotyping',
  lifecycle: 'active' as const,
};
