/**
 * App composition — assembles capabilities, platform and shared layers.
 *
 * Ownership: app/
 * Answers: which capabilities are enabled, how they are composed, how the
 * app runs. Domain internals belong in capabilities/* (§7).
 */

import { lazy, Suspense, useEffect } from 'react';
import { BrowserRouter as Router, Navigate, matchPath, useLocation, useRoutes } from 'react-router-dom';
import { ErrorBoundary, FallbackProps } from 'react-error-boundary';
import { BijMantraDesktop } from '@/app/shell';
import { SyncProvider } from '@/platform/sync';
import { NotificationProvider } from '@/components/notifications/NotificationSystem';
import { IS_DEV } from '@/config';
import { useAuthHydrated, useAuthStore } from '@/platform/auth/auth';
import { createAppRoutes } from '@/app/routing';
import { readinessPath } from '@/app/assurance/paths';
import { ShellSubsystemBoundary } from '@/app/shell/ShellSubsystemBoundary';

const DeveloperNote = typeof __AUM_ASSURANCE__ !== 'undefined' && __AUM_ASSURANCE__
  ? lazy(() => import('@/app/assurance/DeveloperNote'))
  : null;

function ErrorFallback({ error, resetErrorBoundary }: FallbackProps) {
  return (
    <div className="bg-shell-panel border-shell shadow-shell relative z-[9999] mx-auto m-4 flex max-w-lg flex-col items-center justify-center rounded-3xl border p-8 text-shell">
      <h2 className="mb-2 text-xl font-bold text-shell">Application Error</h2>
      <p className="text-shell-muted mb-6 break-words text-center text-sm">
        {error instanceof Error ? error.message : String(error)}
      </p>
      <button
        type="button"
        onClick={resetErrorBoundary}
        className="rounded-2xl bg-prakruti-patta px-6 py-2 font-medium text-white"
      >
        Recover Session
      </button>
    </div>
  );
}

function PageSuspenseFallback() {
  return (
    <div className="flex items-center justify-center min-h-[50vh] w-full">
      <div className="flex flex-col items-center justify-center gap-4">
        <div className="h-8 w-8 animate-spin rounded-full border-b-2 border-prakruti-patta" />
        <div className="text-shell-muted text-sm font-medium tracking-[0.3em] uppercase">Loading App Module...</div>
      </div>
    </div>
  );
}

function AppRoutes() {
  const routes = createAppRoutes();
  const element = useRoutes(routes);
  return element;
}

function AppLayout() {
  const location = useLocation();
  // Public routes own their own gating: the IdP redirect target must render
  // while no session exists yet, or the callback can never complete.
  const isLogin = location.pathname === '/login';
  const isAuthCallback = location.pathname === '/auth/callback';
  const isPublicRoute = isLogin || isAuthCallback;
  const hasHydrated = useAuthHydrated();
  const isAuthenticated = useAuthStore((s) => s.isAuthenticated);
  const isAuthInitialized = useAuthStore((s) => s.isAuthInitialized);
  const isExternalAuthEnabled = useAuthStore((s) => s.isExternalAuthEnabled());
  const initializeAuth = useAuthStore((s) => s.initializeAuth);
  const loginWithIdentityProvider = useAuthStore((s) => s.loginWithIdentityProvider);
  const token = useAuthStore((s) => s.token);

  useEffect(() => {
    if (!hasHydrated) return;
    if (isPublicRoute && isExternalAuthEnabled) return;
    void initializeAuth();
  }, [hasHydrated, initializeAuth, isExternalAuthEnabled, isPublicRoute]);

  useEffect(() => {
    if (isPublicRoute || !hasHydrated || !isAuthInitialized || isAuthenticated || !isExternalAuthEnabled) return;
    void loginWithIdentityProvider();
  }, [hasHydrated, isAuthInitialized, isAuthenticated, isExternalAuthEnabled, isPublicRoute, loginWithIdentityProvider]);

  if (isLogin) {
    if (hasHydrated && isAuthInitialized && isAuthenticated && token) return <Navigate to="/gateway" replace />;
    return <AppRoutes />;
  }

  if (isAuthCallback) {
    return (
      <Suspense fallback={<PageSuspenseFallback />}>
        <AppRoutes />
      </Suspense>
    );
  }

  if (!hasHydrated || !isAuthInitialized) return null;
  if (IS_DEV) {
    // Dev bypass: skip auth for experimentation against aum backend
  } else if (!isAuthenticated || !token) {
    if (isExternalAuthEnabled) return null;
    return <Navigate to="/login" replace />;
  }

  return (
    <BijMantraDesktop
      pageFooter={DeveloperNote && !matchPath(readinessPath, location.pathname) ? (
        <ShellSubsystemBoundary name="Developer’s Note" fallback={null}>
          <Suspense fallback={null}><DeveloperNote /></Suspense>
        </ShellSubsystemBoundary>
      ) : undefined}
    >
      <ErrorBoundary FallbackComponent={ErrorFallback} onReset={() => (window.location.href = '/')}>
        <Suspense fallback={<PageSuspenseFallback />}>
          <AppRoutes />
        </Suspense>
      </ErrorBoundary>
    </BijMantraDesktop>
  );
}

export function App() {
  return (
    <Router>
      <NotificationProvider>
        <SyncProvider>
          <div className="app-theme-bridge bg-page text-heading min-h-screen">
            <AppLayout />
          </div>
        </SyncProvider>
      </NotificationProvider>
    </Router>
  );
}

export default App;
