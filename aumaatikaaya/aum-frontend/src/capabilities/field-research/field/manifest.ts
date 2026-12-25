/**
 * Field capability manifest.
 */

export const fieldManifest = {
  id: 'field',
  title: 'Field',
  description: 'Field operations, layout, harvest, nursery and yield mapping.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['breeding', 'trials'],
  requiredPermissions: ['field.read'],
  requiredDataScopes: ['organization', 'field'],
  navigation: {
    label: 'Field',
    icon: 'Map',
    section: 'breeding',
    order: 60,
    landingRoute: '/field-map',
  },
  routes: [
    '/field-book',
    '/field-map',
    '/field-layout',
    '/field-planning',
    '/field-scanner',
    '/plot-history',
    '/yield-map',
    '/harvest-log',
    '/harvest-management',
    '/nursery-management',
    '/labels',
  ],
  ownerDomain: 'field',
  lifecycle: 'active' as const,
};
