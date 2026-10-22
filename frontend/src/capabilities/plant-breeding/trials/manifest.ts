/**
 * Trials capability manifest — public declaration.
 * Ownership: capabilities/trials
 */

export const trialsManifest = {
  id: 'trials',
  title: 'Trials',
  description: 'Trial design, network, planning, summary and multi-environment analysis.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['breeding'],
  requiredPermissions: ['trials.read'],
  requiredDataScopes: ['organization', 'trial'],
  navigation: {
    label: 'Trials',
    icon: 'Beaker',
    section: 'breeding',
    order: 30,
    landingRoute: '/trials',
  },
  routes: [
    '/trial-design',
    '/trial-network',
    '/trial-planning',
    '/trial-summary',
    '/trial-comparison',
    '/experiment-designer',
    '/stability-analysis',
  ],
  ownerDomain: 'trials',
  lifecycle: 'active' as const,
};
