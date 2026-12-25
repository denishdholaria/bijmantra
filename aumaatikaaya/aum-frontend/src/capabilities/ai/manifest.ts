
/**
 * AI manifest.
 */
export const aiManifest = {
  id: 'ai',
  title: 'AI',
  description: 'AI vision, Reevu, DevGuru and assistant.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: [],
  requiredPermissions: ['ai.read'],
  requiredDataScopes: ['organization'],
  navigation: { label: 'AI', icon: 'SquareSparkles', section: 'ai', order: 95, landingRoute: '/ai-assistant' },
  routes: [
    '/reevu',
    '/reevu/*',
    '/reeva',
    '/veena',
    '/ai-assistant',
    '/ai-vision',
    '/vision/*',
    '/devguru',
    '/chrome-ai',
    '/insights',
    '/apex-analytics',
    '/plant-vision',
    '/plant-vision/*',
    '/design-preview',
    '/ai-settings',
    '/ai-diagnostics',
  ],
  ownerDomain: 'ai',
  lifecycle: 'active' as const,
};
