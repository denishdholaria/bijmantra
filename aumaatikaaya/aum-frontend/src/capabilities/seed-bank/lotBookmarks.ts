import { matchPath } from 'react-router-dom'

// Static names take precedence over lot IDs, including in saved personal navigation.
export const lotBookmarks = [
  ['/seedlots', 'list'],
  ['/seedlots/registry', 'list'],
  ['/seed-operations/lots', 'list'],
  ['/seedlots/new', 'register'],
  ['/seedlots/registry/:lotId', 'detail'],
  ['/seedlots/:id', 'detail'],
  ['/seedlots/:id/edit', 'correction'],
] as const

export type LotDestination = typeof lotBookmarks[number][1]
const catalogue = '/seed-bank/lots'

export function lotBookmarkPath(pathname: string, destination: LotDestination) {
  if (destination === 'list') return catalogue
  if (destination === 'register') return catalogue + '/new'
  // Router params have already decoded escaped separators. Copy the original segment once.
  const parts = pathname.split('/').filter(Boolean)
  return catalogue + '/' + parts.at(destination === 'correction' ? -2 : -1)
}

export function researchLotShortcut(path: string) {
  const pathname = path.split(/[?#]/, 1)[0]
  const bookmark = lotBookmarks.find(([pattern]) => matchPath(pattern, pathname))
  const target = bookmark ? lotBookmarkPath(pathname, bookmark[1]) : pathname.replace(/\/+$/, '')
  if (target !== catalogue && !matchPath(catalogue + '/:lotId', target)) return undefined
  return {
    path: target + path.slice(pathname.length),
    label: target === catalogue + '/new' ? 'Register seed lot' : 'Research Seed Lots',
  }
}
