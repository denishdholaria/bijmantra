const catalogue = '/seed-bank/lots'

// These URLs already name their owner. A previously selected workspace can be unrelated.
export function hasSeedOwner(pathname: string) {
  return /^\/seed-(?:bank|operations)(?:\/|$)/.test(pathname)
}

// Keep the accession selection only on the catalogue crumb, never on an unrelated parent.
export function researchBreadcrumb(path: string, location: { search: string; hash: string }) {
  if (path === catalogue) return { label: 'Research Seed Lots', path: path + location.search + location.hash }
  if (path === catalogue + '/new') return { label: 'Register seed lot', path }
  return undefined
}
