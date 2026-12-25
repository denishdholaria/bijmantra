
/**
 * Administration manifest.
 */
export const administrationManifest = {
  id: 'administration',
  title: 'Administration',
  description: 'Users, settings, audit and system.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: [],
  requiredPermissions: ['admin.read'],
  requiredDataScopes: ['organization'],
  navigation: { label: 'Administration', icon: 'Settings', section: 'admin', order: 100, landingRoute: '/settings' },
  routes: ['/settings','/admin/*','/audit-log'],
  ownerDomain: 'administration',
  lifecycle: 'active' as const,
};
