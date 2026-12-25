/**
 * Breeding capability manifest — public declaration.
 * Ownership: capabilities/breeding
 * Lifecycle: active — breeding is a core product capability.
 */

export const breedingManifest = {
  id: 'breeding',
  title: 'Breeding',
  description: 'Programs, trials, studies, locations, crosses and selection workflows.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['germplasm'],
  requiredPermissions: ['breeding.read'],
  requiredDataScopes: ['organization', 'breeding_program'],
  navigation: {
    label: 'Breeding',
    icon: 'Wheat',
    section: 'breeding',
    order: 20,
    landingRoute: '/programs',
  },
  routes: [
    '/programs',
    '/programs/new',
    '/programs/:programDbId',
    '/programs/:programDbId/edit',
    '/trials',
    '/trials/new',
    '/trials/:trialDbId',
    '/trials/:trialDbId/edit',
    '/trials/:trialDbId/edit',
    '/studies',
    '/studies/new',
    '/studies/:studyDbId',
    '/studies/:studyDbId/edit',
    '/locations',
    '/locations/new',
    '/locations/:locationDbId',
    '/locations/:locationDbId/edit',
    '/crosses',
    '/crosses/new',
    '/crosses/:id',
    '/crosses/:id/edit',
    '/crossingprojects',
    '/plannedcrosses',
    '/crossingplanner',
  ],
  ownerDomain: 'breeding',
  lifecycle: 'active' as const,
};
