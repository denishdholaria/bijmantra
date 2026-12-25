
/**
 * Seed Bank capability manifest.
 */
export const seedBankManifest = {
  id: 'seed-bank',
  title: 'Seed Bank',
  description: 'Accessions, research seed lots, vaults, conservation and exchange.',
  version: '1.0.0',
  enabledByDefault: true,
  dependencies: ['germplasm'],
  requiredPermissions: ['seed_bank.read'],
  requiredDataScopes: ['organization', 'vault'],
  navigation: { label: 'Seed Bank', icon: 'Archive', section: 'germplasm', order: 15, landingRoute: '/seed-bank/dashboard' },
  routes: ['/seed-bank/*', '/seedrequest'],
  ownerDomain: 'seed-bank',
  lifecycle: 'active' as const,
};
