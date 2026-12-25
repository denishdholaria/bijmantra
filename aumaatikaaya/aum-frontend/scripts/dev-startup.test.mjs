import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createLogger, createServer } from 'vite'

// Run from aum-frontend: bun test scripts/dev-startup.test.mjs
// Exercises the actual dev configuration and CSS, without an API or database.
for (const configLoader of ['bundle', 'native']) {
  test(`dev config and Tailwind CSS load without startup warnings (${configLoader})`, { timeout: 30000 }, async () => {
    const warnings = []
    const logger = createLogger('silent')
    logger.warn = (message) => warnings.push(message)
    logger.warnOnce = logger.warn
    const server = await createServer({
      configLoader,
      customLogger: logger,
      server: { middlewareMode: true, hmr: false },
      optimizeDeps: { noDiscovery: true, entries: [], include: [] },
    })
    try {
      const transformed = await server.transformRequest('/src/index.css')
      assert.ok(transformed?.code, 'app CSS should compile')
      assert.match(transformed.code, /--background/, 'theme variables must survive')
      assert.match(transformed.code, /--prakruti-/, 'imported theme CSS must survive')
      assert.match(transformed.code, /@keyframes/, 'generated animations must survive')
      assert.deepEqual(warnings, [])
    } finally {
      await server.close()
    }
  })
}
