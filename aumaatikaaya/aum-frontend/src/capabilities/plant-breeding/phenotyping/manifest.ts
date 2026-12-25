/**
 * Phenotyping capability manifest.
 * Ownership: capabilities/phenotyping
 */

export const phenotypingManifest = {
  id: 'phenotyping',
  title: 'Phenotyping',
  description: 'Traits, scales, observations, events, images and data quality.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['breeding', 'seed-bank'],
  requiredPermissions: ['phenotyping.read'],
  requiredDataScopes: ['organization', 'observation'],
  navigation: {
    label: 'Phenotyping',
    icon: 'Microscope',
    section: 'breeding',
    order: 40,
    landingRoute: '/traits',
  },
  routes: [
    '/traits',
    '/traits/new',
    '/traits/:id',
    '/traits/:id/edit',
    '/scales',
    '/observations',
    '/observations/collect',
    '/observationunits',
    '/observationunits/new',
    '/events',
    '/images',
    '/ontologies',
    '/variables/td-preview',
    '/data-quality',
    '/comparison',
    '/phenotype-analysis',
    '/phenomic-selection',
    '/phenomic-upload',
  ],
  ownerDomain: 'phenotyping',
  lifecycle: 'active' as const,
};
