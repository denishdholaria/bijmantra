import React from 'react'
import ReactDOM from 'react-dom/client'
import { QueryClientProvider } from '@tanstack/react-query'
import { Toaster } from '@/components/ui/sonner'
import { SyncProvider } from '@/platform/sync/SyncContext'
import { queryClient } from '@/shared/lib/query-client'
import App from './App.tsx'
// import App from './AppDebug.tsx'
import './index.css'
import { registerSW } from 'virtual:pwa-register'
import { initSentry } from '@/shared/lib/sentry'
import { installFetchTracing } from '@/shared/lib/tracing/http'
import { authBearerHeader } from '@/platform/auth/current-token'
import { devIdentityHeaders } from '@/config'
import { backgroundSyncService } from '@/platform/sync/BackgroundSyncService'
import { attachAuthTransportSync } from '@/platform/auth/transport'

// Simplified initialization for debugging

initSentry()
installFetchTracing()

// Global auth unification: attach bearer + dev identity headers to all raw fetches.
const _originalFetch = window.fetch.bind(window);
window.fetch = async (input: RequestInfo | URL, init?: RequestInit) => {
  const headers = new Headers(init?.headers || {});
  const auth = authBearerHeader();
  if (auth && !headers.has('Authorization')) headers.set('Authorization', auth);
  const dev = devIdentityHeaders();
  for (const [k, v] of Object.entries(dev)) {
    if (!headers.has(k)) headers.set(k, v);
  }
  return _originalFetch(input, { ...init, headers });
};


// Global error handler for uncaught errors
window.onerror = (message, source, lineno, colno, error) => {
  console.error('[Bijmantra] Global error:', { message, source, lineno, colno, error })
  const root = document.getElementById('root')
  if (root) {
    root.innerHTML = `
      <div style="padding: 20px; font-family: system-ui;">
        <h1 style="color: red;">JavaScript Error</h1>
        <p><strong>Message:</strong> ${message}</p>
        <p><strong>Source:</strong> ${source}</p>
        <p><strong>Line:</strong> ${lineno}, Column: ${colno}</p>
        <pre style="background: #f5f5f5; padding: 10px; overflow: auto;">${error?.stack || 'No stack trace'}</pre>
        <button onclick="window.location.reload()">Reload</button>
      </div>
    `
  }
  return true
}

// Handle unhandled promise rejections
window.onunhandledrejection = (event) => {
  console.error('[Bijmantra] Unhandled promise rejection:', event.reason)
}

// Simple error boundary
class SimpleErrorBoundary extends React.Component<
  { children: React.ReactNode },
  { hasError: boolean; error: Error | null }
> {
  constructor(props: { children: React.ReactNode }) {
    super(props)
    this.state = { hasError: false, error: null }
  }

  static getDerivedStateFromError(error: Error) {
    return { hasError: true, error }
  }

  componentDidCatch(error: Error, info: React.ErrorInfo) {
    console.error('[Bijmantra] React Error:', error)
    console.error('[Bijmantra] Component Stack:', info.componentStack)
  }

  render() {
    if (this.state.hasError) {
      return (
        <div style={{ padding: '20px', fontFamily: 'system-ui' }}>
          <h1 style={{ color: 'red' }}>Something went wrong</h1>
          <pre style={{ background: '#f5f5f5', padding: '10px', overflow: 'auto' }}>
            {this.state.error?.message}
          </pre>
          <pre style={{ background: '#f5f5f5', padding: '10px', overflow: 'auto', fontSize: '12px' }}>
            {this.state.error?.stack}
          </pre>
          <button onClick={() => window.location.reload()}>Reload</button>
        </div>
      )
    }
    return this.props.children
  }
}

const rootElement = document.getElementById('root')

if (!rootElement) {
  console.error('[Bijmantra] Root element not found!')
} else {
  try {
    const root = ReactDOM.createRoot(rootElement)
    root.render(
      <React.StrictMode>
        <SimpleErrorBoundary>
          <QueryClientProvider client={queryClient}>
            <SyncProvider>
              <App />
            </SyncProvider>
            <Toaster richColors position="top-right" />
          </QueryClientProvider>
        </SimpleErrorBoundary>
      </React.StrictMode>,
    )
  } catch (error) {
    console.error('[Bijmantra] Error during render:', error)
    rootElement.innerHTML = `
      <div style="padding: 20px; font-family: system-ui;">
        <h1 style="color: red;">Render Error</h1>
        <pre style="background: #f5f5f5; padding: 10px; overflow: auto;">${error instanceof Error ? error.stack : String(error)}</pre>
        <button onclick="window.location.reload()">Reload</button>
      </div>
    `
  }
}

import { IS_PROD } from './config.ts'

if (IS_PROD) {
  const updateSW = registerSW({
    onNeedRefresh() {
      const shouldUpdate = window.confirm('A new Bijmantra update is available. Refresh now?')
      if (shouldUpdate) {
        updateSW(true)
      }
    },
    onOfflineReady() {
    },
  })
}

backgroundSyncService.attachOnlineSync()

// Keep the platform-owned canonical transport's credentials in sync with
// the auth store lifecycle (login / logout / refresh / rotation).
attachAuthTransportSync()
