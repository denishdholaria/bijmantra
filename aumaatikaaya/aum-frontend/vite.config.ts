import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import { VitePWA } from 'vite-plugin-pwa'
import path from 'path'
import { assurancePlugin } from './scripts/assurance/vite.ts'
import rustApiProxy from './src/shared/lib/api-proxy.json' with { type: 'json' }
import {
  isUnmappedApiPath,
  unmappedApiLogLine,
  unmappedApiResponse,
} from './src/shared/lib/api-proxy-legacy-fallback.ts'

/**
 * The legacy Python prototype. Not a promotion source and not a fallback
 * obligation: it exists only so retained prototype flows still resolve in
 * development, and nothing here may treat it as cell authority.
 */
const LEGACY_API_TARGET = process.env.AUM_DEV_API_TARGET || 'http://localhost:8080'

// https://vitejs.dev/config/
const viteOptions = (assuranceEnabled: boolean) => defineConfig({
  define: {
    __AUM_ASSURANCE__: JSON.stringify(assuranceEnabled),
  },
  plugins: [
    react(),
    assurancePlugin(assuranceEnabled),
    VitePWA({
      registerType: 'prompt',
      strategies: 'injectManifest',
      srcDir: 'src',
      filename: 'service-worker.js',
      injectManifest: {
        globPatterns: ['**/*.{js,css,html,svg,png,ico,woff2}'],
      },
      includeAssets: [
        'logo.png',
        'icons/icon-192x192.png',
        'icons/icon-512x512.png',
      ],
      manifest: {
        name: 'Bijmantra - One Seed. Infinite Worlds.',
        short_name: 'Bijmantra',
        description: 'Connectivity-resilient plant breeding platform for field-ready science.',
        start_url: '/',
        display: 'standalone',
        display_override: ['window-controls-overlay', 'standalone', 'browser'],
        background_color: '#020617',
        theme_color: '#10b981',
        orientation: 'portrait-primary',
        categories: ['science', 'productivity', 'education'],
        icons: [
          { src: '/icons/icon-192x192.png', sizes: '192x192', type: 'image/png' },
          { src: '/icons/icon-512x512.png', sizes: '512x512', type: 'image/png' },
          {
            src: '/icons/icon-512x512.png',
            sizes: '512x512',
            type: 'image/png',
            purpose: 'any maskable',
          },
        ],
      },
      devOptions: {
        enabled: false,
      },
    }),
  ],
  optimizeDeps: {
    entries: ['index.html'],
    include: ['echarts-for-react/esm/core', '@e965/xlsx'],
  },
  resolve: {
    alias: {
      '@': path.resolve(import.meta.dirname, './src'),
    },
  },
  build: {
    target: 'es2022',
    cssCodeSplit: true,
    modulePreload: {
      polyfill: false,
    },
    rollupOptions: {
      treeshake: {
        moduleSideEffects: false,
      },
      output: {
        // Manual chunking to split the 1.5MB index vendor bundle into smaller pieces.
        // Each group depends ONLY on react/react-dom — no circular deps between groups.
        //
        // Previous attempt broke Vercel with "Cannot access X before initialization" because
        // it split react itself across chunks. This version keeps react+react-dom together
        // as the base layer and only splits independent vendor trees.
        manualChunks(id) {
          if (!id.includes('node_modules')) return;

          // Base layer: react-dom + scheduler (must stay together, depends on react)
          if (id.includes('/react-dom/') || id.includes('/scheduler/')) {
            return 'vendor-react';
          }
          // react core stays in the default index chunk (shared by everything)

          // Routing layer
          if (id.includes('/react-router') || id.includes('/@remix-run/router')) {
            return 'vendor-router';
          }

          // Data layer: TanStack Query + Table + Virtual
          if (id.includes('/@tanstack/')) {
            return 'vendor-query';
          }

          // UI motion: framer-motion
          if (id.includes('/framer-motion/') || id.includes('/motion-dom/') || id.includes('/motion-utils/')) {
            return 'vendor-motion';
          }

          // Toast: sonner
          if (id.includes('/sonner/')) {
            return 'vendor-sonner';
          }

          // Radix UI primitives (used by all shadcn components) + floating-ui (radix dependency)
          if (id.includes('/@radix-ui/') || id.includes('/@floating-ui/')) {
            return 'vendor-radix';
          }

          // Real-time: socket.io-client + engine.io
          if (id.includes('/socket.io-client/') || id.includes('/@socket.io/') || id.includes('/socket.io-parser/') || id.includes('/engine.io-client/') || id.includes('/engine.io-parser/')) {
            return 'vendor-socket';
          }

          // Date utilities
          if (id.includes('/date-fns/')) {
            return 'vendor-date';
          }

          // Form handling
          if (id.includes('/react-hook-form/') || id.includes('/@hookform/')) {
            return 'vendor-form';
          }

          // Drawer component (vaul)
          if (id.includes('/vaul/')) {
            return 'vendor-radix'; // Bundle with radix since it's a UI primitive
          }

          // Search: Meilisearch client
          if (id.includes('/meilisearch/')) {
            return 'vendor-search';
          }

          // Schema validation: Zod
          if (id.includes('/zod/')) {
            return 'vendor-zod';
          }

          // Command palette: cmdk
          if (id.includes('/cmdk/')) {
            return 'vendor-radix'; // Bundles with radix (UI primitive)
          }

          // Charts (heavy)
          if (id.includes('/echarts/') || id.includes('/zrender/')) {
            return 'vendor-charts';
          }

          // Math/data
          if (id.includes('/ml-matrix/') || id.includes('/simple-statistics/')) {
            return 'vendor-math';
          }
        },
      },
    },
    chunkSizeWarningLimit: 1100, // Largest chunk is index at ~1058KB (app framework shell + 350 routes)
    sourcemap: false, // Disable sourcemaps in production for smaller builds
  },
  server: {
    fs: {
      deny: [
        '.env', '.env.*', '*.{crt,pem,key,p12,pfx,cer,der}', '.npmrc', '.yarnrc.yml', '**/.git/**',
        '**/module-assurance/**', '**/MODULE-ASSURANCE-REGISTRY-GOAL.md',
      ],
    },
    port: parseInt(process.env.FRONTEND_PORT || '5656'),
    allowedHosts: ['0.bijmantra.org', 'app.bijmantra.org', 'localhost', '.app.github.dev', '.github.dev'],
    proxy: {
      '/api/v2': {
        target: LEGACY_API_TARGET,
        changeOrigin: true,
      },
      '/brapi': {
        target: LEGACY_API_TARGET,
        changeOrigin: true,
      },
      '/api': {
        target: LEGACY_API_TARGET,
        changeOrigin: true,
        // Frontend routes like /api-explorer must NOT be proxied — only real
        // API calls (which carry an Accept: application/json or /api/v2 prefix
        // in practice). Bypass on exact SPA-route collisions so the router
        // serves the page instead of forwarding to the backend.
        bypass(req) {
          if (req.url && /^\/api-explorer(?:$|\?|#)/.test(req.url)) {
            return req.url
          }
          return undefined
        },
        // Configure for SSE streaming endpoints
        configure: (proxy) => {
          proxy.on('proxyReq', (proxyReq, req) => {
            // Disable buffering for streaming endpoints
            if (req.url?.includes('/chat/stream')) {
              proxyReq.setHeader('X-Accel-Buffering', 'no');
            }
          });
          // An unproxied /api/v2 path reaching here has no owning Rust cell:
          // the table above deliberately claims only implemented resources, and
          // everything else falls back to the legacy prototype. When that
          // prototype is not running, say so by name. A bare 502 hides a
          // capability gap behind an unreachable retired backend, which reads
          // like a server fault instead of the ownership decision it is.
          proxy.on('error', (err, req, res) => {
            if (!('writeHead' in res) || res.headersSent || !isUnmappedApiPath(req.url)) return;
            const ownedPaths = rustApiProxy.map(({ prefix }) => prefix);
            // http-proxy surfaces connection failures with an empty message on
            // some versions, so fall back to the error code before logging it.
            const reason = err.message ||
              ('code' in err && typeof err.code === 'string' ? err.code : 'unknown error');
            console.error(
              unmappedApiLogLine(req.method ?? 'GET', req.url!, LEGACY_API_TARGET, reason, ownedPaths),
            );
            const { status, body } = unmappedApiResponse(req.url!, LEGACY_API_TARGET, ownedPaths);
            res.writeHead(status, { 'content-type': 'application/json' });
            res.end(body);
          });
        },
      },
      '/__meilisearch': {
        target: 'http://localhost:7700',
        changeOrigin: true,
      },
      // WebSocket support for Socket.IO
      '/ws': {
        target: 'http://localhost:8000',
        changeOrigin: true,
        ws: true,
      },
    },
  },
})

export default defineConfig(({ command, mode, isPreview }) => viteOptions(
  command === 'serve' && mode === 'development' && !isPreview && process.env.AUM_MODULE_ASSURANCE === '1',
))
