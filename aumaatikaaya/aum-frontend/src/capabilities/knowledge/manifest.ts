
/**
 * Knowledge manifest.
 */
export const knowledgeManifest = {
  id: 'knowledge',
  title: 'Knowledge',
  description: 'Knowledge graph, research assets and FAIR exchange.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: [],
  requiredPermissions: ['knowledge.read'],
  requiredDataScopes: ['organization','asset'],
  navigation: { label: 'Knowledge', icon: 'BookOpen', section: 'knowledge', order: 90, landingRoute: '/knowledge-graph' },
  routes: ['/knowledge-graph','/knowledge/research-assets','/data/federated-assets'],
  ownerDomain: 'knowledge',
  lifecycle: 'active' as const,
};
