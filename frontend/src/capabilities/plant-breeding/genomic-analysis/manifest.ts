/**
 * Genomics capability manifest.
 */

export const genomicsManifest = {
  id: 'genomics',
  title: 'Genomics',
  description: 'Molecular breeding, QTL, GWAS, genomic selection and population genetics.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['germplasm', 'breeding'],
  requiredPermissions: ['genomics.read'],
  requiredDataScopes: ['organization', 'genotype'],
  navigation: {
    label: 'Genomics',
    icon: 'Dna',
    section: 'breeding',
    order: 50,
    landingRoute: '/genomic-selection',
  },
  routes: [
    '/genomic-selection',
    '/qtl-mapping',
    '/gxe-interaction',
    '/haplotype-analysis',
    '/linkage-disequilibrium',
    '/population-genetics',
    '/marker-assisted-selection',
    '/genetic-diversity',
    '/genetic-correlation',
    '/genetic-gain',
  ],
  ownerDomain: 'genomics',
  lifecycle: 'active' as const,
};
