import type { Plugin } from 'vite'
import { manifestPath } from '../../src/app/assurance/paths.ts'
import { buildManifest } from './registry.ts'

const localHosts = ['localhost', '127.0.0.1', '::1']
const loopbackPeers = new Set(['127.0.0.1', '::1', '::ffff:127.0.0.1'])
const loopbackHost = /^(?:localhost|127\.0\.0\.1|\[::1\])(?::\d+)?$/i

export function assurancePlugin(enabled: boolean): Plugin {
  return {
    name: 'aum-module-assurance',
    configResolved(config) {
      const host = config.server.host
      if (enabled && host && (typeof host !== 'string' || !localHosts.includes(host))) {
        throw new Error('Module Assurance requires a loopback-only Vite server.')
      }
    },
    configureServer(server) {
      let pending: ReturnType<typeof buildManifest> | undefined
      server.middlewares.use((req, res, next) => {
        if (req.url?.split('?')[0] !== manifestPath) return next()
        res.setHeader('Cache-Control', 'no-store')
        res.setHeader('Content-Type', 'application/json; charset=utf-8')
        res.setHeader('X-Content-Type-Options', 'nosniff')
        const host = req.headers.host ?? ''
        const origin = req.headers.origin
        if (!enabled || req.method !== 'GET' || !loopbackPeers.has(req.socket.remoteAddress ?? '') ||
            !loopbackHost.test(host) || req.headers['sec-fetch-site'] === 'cross-site' ||
            (origin && origin !== `http://${host}` && origin !== `https://${host}`)) {
          res.statusCode = 404
          res.end(JSON.stringify({ error: 'Assurance unavailable' }))
          return
        }
        pending ??= buildManifest().finally(() => { pending = undefined })
        void pending.then(manifest => res.end(JSON.stringify(manifest))).catch((error: unknown) => {
          server.config.logger.error(`Module Assurance: ${String(error)}`)
          res.statusCode = 503
          res.end(JSON.stringify({ error: 'Unable to read the assurance registry. See the local Vite log.' }))
        })
      })
    },
  }
}
