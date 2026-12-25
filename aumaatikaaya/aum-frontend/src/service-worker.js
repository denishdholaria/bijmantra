/// <reference lib="webworker" />
 

import { clientsClaim, setCacheNameDetails } from 'workbox-core'
import { addPlugins, precacheAndRoute, cleanupOutdatedCaches } from 'workbox-precaching'
import { registerRoute } from 'workbox-routing'
import { StaleWhileRevalidate, CacheFirst, NetworkFirst } from 'workbox-strategies'
import { ExpirationPlugin } from 'workbox-expiration'
import { CacheableResponsePlugin } from 'workbox-cacheable-response'
import { BackgroundSyncPlugin } from 'workbox-background-sync'

self.skipWaiting()
clientsClaim()

// Discard older precaches that may contain SPA fallback HTML under a bundle URL.
// Refresh from the network on install in case the HTTP cache has the same response.
setCacheNameDetails({ precache: 'precache-v3' })
const isBundledCode = request => /^\/assets\/.*\.(?:[cm]?js|css)$/.test(new URL(request.url).pathname)
addPlugins([{
  requestWillFetch({ request, event }) {
    return event?.type === 'install' && isBundledCode(request)
      ? new Request(request, { cache: 'reload' })
      : request
  },
  cacheWillUpdate({ request, response }) {
    if (!response.ok) return null
    if (isBundledCode(request) && /^text\/html\b/i.test(response.headers.get('content-type') ?? '')) {
      return null
    }
    return response
  },
}])

precacheAndRoute(self.__WB_MANIFEST || [])
cleanupOutdatedCaches()

// Do not add a second precacheAndRoute() list here. Workbox's precache is a
// singleton: entries from every call land in one install-time cache list. The
// manifest, the PWA icons and the logo are already in __WB_MANIFEST (the icons
// via includeAssets in vite.config.ts), so re-adding them with `revision: null`
// produced a second URL for the same resource - "manifest.webmanifest" against
// "manifest.webmanifest?__WB_REVISION__=<hash>" - and workbox rejected the whole
// install with add-to-cache-list-conflicting-entries. A rejected install means
// the service worker never activates, so clients keep serving a stale precache
// and freshly published builds never appear.

registerRoute(
  ({ request }) => request.mode === 'navigate',
  new NetworkFirst({
    cacheName: 'app-shell-cache',
    networkTimeoutSeconds: 4,
    plugins: [new CacheableResponsePlugin({ statuses: [0, 200] })],
  }),
)

registerRoute(
  ({ url }) => url.pathname.startsWith('/brapi/v2/traits') || url.pathname.startsWith('/brapi/v2/studies'),
  new StaleWhileRevalidate({
    cacheName: 'scientific-metadata-cache',
    plugins: [
      new CacheableResponsePlugin({ statuses: [0, 200] }),
      new ExpirationPlugin({ maxEntries: 200, maxAgeSeconds: 24 * 60 * 60 }),
    ],
  }),
)

registerRoute(
  ({ url }) => url.pathname.startsWith('/api/v2/datasets') || url.pathname.includes('/dataset'),
  new StaleWhileRevalidate({
    cacheName: 'dataset-cache',
    plugins: [
      new CacheableResponsePlugin({ statuses: [0, 200] }),
      new ExpirationPlugin({ maxEntries: 60, maxAgeSeconds: 7 * 24 * 60 * 60 }),
    ],
  }),
)

registerRoute(
  ({ request, url }) => request.destination === 'image' || url.pathname.startsWith('/uploads/'),
  new CacheFirst({
    cacheName: 'field-images-cache',
    plugins: [
      new CacheableResponsePlugin({ statuses: [0, 200] }),
      new ExpirationPlugin({ maxEntries: 300, maxAgeSeconds: 7 * 24 * 60 * 60 }),
    ],
  }),
)

const observationQueue = new BackgroundSyncPlugin('observation-queue', {
  maxRetentionTime: 24 * 60,
})

registerRoute(
  ({ request, url }) =>
    request.method === 'POST' &&
    (url.pathname.startsWith('/brapi/v2/observations') || url.pathname.startsWith('/api/v2/pwa/drafts/sync')),
  new NetworkFirst({
    cacheName: 'observation-write-through',
    plugins: [observationQueue],
  }),
  'POST',
)

self.addEventListener('push', (event) => {
  if (!event.data) return
  let payload = {}
  try {
    payload = event.data.json()
  } catch {
    payload = { title: 'Bijmantra update', body: event.data.text() }
  }

  const title = payload.title || 'Bijmantra'
  const body = payload.body || 'You have a new field update.'
  const data = payload.data || {}

  event.waitUntil(
    self.registration.showNotification(title, {
      body,
      icon: '/icons/icon-192x192.png',
      badge: '/icons/icon-72x72.png',
      data,
    }),
  )
})

self.addEventListener('notificationclick', (event) => {
  event.notification.close()
  const target = event.notification?.data?.url || '/'
  event.waitUntil(clients.openWindow(target))
})

self.addEventListener('message', (event) => {
  if (event.data && event.data.type === 'SKIP_WAITING') {
    self.skipWaiting()
  }
})
