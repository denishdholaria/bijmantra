/**
 * Authentication Store (Zustand)
 * 
 * Handles user authentication and organization context.
 * The login response now includes organization info to determine:
 * - Whether user is in Demo Organization (sees demo data)
 * - Whether user uses organization-scoped prototype data
 * 
 * HYDRATION: Uses Zustand persist middleware with proper hydration tracking.
 * The _hasHydrated flag is set via onRehydrateStorage callback AND a fallback
 * subscription to ensure it's always set even if the callback timing varies.
 */

import { create } from 'zustand'
import { persist, createJSONStorage } from 'zustand/middleware'
import { AUTH_PROVIDER, type AuthProvider } from '@/config'
import { clearTenantClientState } from '@/lib/auth-lifecycle'
import { apiClient } from '@/lib/api-client'
import {
  clearKeycloakSession,
  initializeKeycloakAuth,
  isKeycloakAuthEnabled,
  loginWithKeycloak,
  logoutFromKeycloak,
  subscribeKeycloakToken,
  validateKeycloakSession,
} from '@/lib/keycloak-auth'
import { publishAuthToken } from '@/platform/auth/current-token';
import {
  activeOrgFromToken,
  clearZitadelSession,
  initializeZitadelAuth,
  isZitadelAuthEnabled,
  loginWithZitadel,
  logoutFromZitadel,
  membershipsFromToken,
  subscribeZitadelToken,
  validateZitadelSession,
  type ZitadelMembership,
} from '@/platform/auth/zitadel-auth'

/**
 * Single choke point for every token change the store observes, so the auth
 * store and the capability-facing token mirror cannot drift apart.
 */
function applyToken(token: string | null) {
  apiClient.setToken(token);
  publishAuthToken(token);
}

/** External IdP functions selected by AUTH_PROVIDER; null for local auth. */
function externalAuth() {
  if (isZitadelAuthEnabled()) {
    return {
      initialize: initializeZitadelAuth,
      login: loginWithZitadel,
      logout: logoutFromZitadel,
      subscribe: subscribeZitadelToken,
      validate: validateZitadelSession,
      clear: clearZitadelSession,
    }
  }
  if (isKeycloakAuthEnabled()) {
    return {
      initialize: initializeKeycloakAuth,
      login: (orgId?: string) => {
        if (orgId) {
          throw new Error('Organization switching needs the Zitadel provider')
        }
        return loginWithKeycloak()
      },
      logout: logoutFromKeycloak,
      subscribe: subscribeKeycloakToken,
      validate: validateKeycloakSession,
      clear: clearKeycloakSession,
    }
  }
  return null
}

interface User {
  id: string
  email: string
  full_name: string
  organization_id: number | string
  organization_name?: string
  tenant_id?: string
  is_demo: boolean  // Server-determined demo status
  is_active: boolean
  is_superuser: boolean
  roles?: string[]
  permissions?: string[]
}

interface AuthState {
  authProvider: AuthProvider
  user: User | null
  token: string | null
  isAuthenticated: boolean
  isLoading: boolean
  isAuthInitialized: boolean
  error: string | null
  _hasHydrated: boolean  // Track hydration state
  /** Organisations the current token proves membership of (Zitadel). */
  memberships: ZitadelMembership[]
  /** Organisation the current token is scoped to, i.e. the active tenant. */
  activeOrgId: string | null
  isExternalAuthEnabled: () => boolean
  isDemoUser: () => boolean
  initializeAuth: () => Promise<void>
  login: (email: string, password: string) => Promise<void>
  loginWithIdentityProvider: (orgId?: string) => Promise<void>
  switchOrganization: (orgId: string) => Promise<void>
  logout: () => Promise<void>
  clearError: () => void
  validateToken: () => Promise<boolean>
  setHasHydrated: (state: boolean) => void
}

let unsubscribeKeycloakToken: (() => void) | null = null

export const useAuthStore = create<AuthState>()(
  persist(
    (set, get) => ({
      authProvider: AUTH_PROVIDER,
      user: null,
      token: apiClient.getToken(),
      isAuthenticated: !!apiClient.getToken(),
      isLoading: false,
      isAuthInitialized: AUTH_PROVIDER === 'local',
      error: null,
      _hasHydrated: false,
      memberships: [],
      activeOrgId: null,

      isExternalAuthEnabled: () => get().authProvider !== 'local',

      // Server-determined demo status - no client-side guessing
      isDemoUser: () => {
        const user = get().user
        return user?.is_demo ?? false
      },

      setHasHydrated: (state: boolean) => {
        set({ _hasHydrated: state })
      },

      initializeAuth: async () => {
        const external = externalAuth()
        if (!external) {
          apiClient.setExternalSessionValidator(null)
          set({ authProvider: 'local', isAuthInitialized: true })
          return
        }

        if (get().isAuthInitialized) {
          return
        }

        const provider: AuthProvider = get().authProvider !== 'local' ? get().authProvider : AUTH_PROVIDER
        set({ authProvider: provider, isLoading: true, error: null })
        apiClient.setExternalSessionValidator(external.validate)
        applyToken(null)
        set({
          user: null,
          token: null,
          isAuthenticated: false,
          authProvider: provider,
          isLoading: true,
          error: null,
        })

        try {
          if (!unsubscribeKeycloakToken) {
            unsubscribeKeycloakToken = external.subscribe((token) => {
              applyToken(token)
              set((state) => ({
                token,
                user: token ? state.user : null,
                isAuthenticated: Boolean(token) && (provider !== 'zitadel' || state.user !== null),
                memberships: membershipsFromToken(token),
                activeOrgId: activeOrgFromToken(token),
              }))
            })
          }

          const session = await external.initialize()
          if (!session.authenticated || !session.token) {
            applyToken(null)
            set({
              user: null,
              token: null,
              isAuthenticated: false,
              isAuthInitialized: true,
              isLoading: false,
              memberships: [],
              activeOrgId: null,
            })
            return
          }
          applyToken(session.token)
          const user = provider === 'zitadel' ? await apiClient.authService.me() : null
          if (provider === 'zitadel' && (!user?.is_active || !user.tenant_id)) {
            throw new Error('No active pilot organization membership')
          }
          set({
            token: session.token,
            user,
            isAuthenticated: true,
            isAuthInitialized: true,
            isLoading: false,
            error: null,
            memberships: membershipsFromToken(session.token),
            activeOrgId: activeOrgFromToken(session.token),
          })
        } catch (error) {
          const message = error instanceof Error ? error.message : 'Identity session initialization failed'
          if (provider === 'zitadel') external.clear()
          applyToken(null)
          set({
            user: null,
            token: null,
            isAuthenticated: false,
            isAuthInitialized: true,
            isLoading: false,
            error: message,
            memberships: [],
            activeOrgId: null,
          })
        }
      },

      login: async (email: string, password: string) => {
        set({ isLoading: true, error: null })
        try {
          const normalizedEmail = email.trim().toLowerCase()
          const response = await apiClient.authService.login(normalizedEmail, password)
          await clearTenantClientState()
          applyToken(response.access_token)
          
          // Extract user info from login response
          const userData = response.user as User | undefined
          
          set({
            token: response.access_token,
            user: userData || null,
            isAuthenticated: true,
            isLoading: false,
            error: null,
          })
        } catch (error) {
          const message = error instanceof Error ? error.message : 'Login failed'
          applyToken(null)
          set({
            error: message,
            isLoading: false,
            isAuthenticated: false,
            token: null,
            user: null,
          })
          throw error
        }
      },

      loginWithIdentityProvider: async (orgId?: string) => {
        set({ isLoading: true, error: null })
        try {
          const external = externalAuth()
          if (!external) {
            throw new Error('No identity provider configured')
          }
          await external.login(orgId)
        } catch (error) {
          const message = error instanceof Error ? error.message : 'Unable to start identity login'
          set({ isLoading: false, error: message })
          throw error
        }
      },

      switchOrganization: async (orgId: string) => {
        // One active organisation per token, so switching is a fresh
        // authorization scoped to the chosen org rather than a local edit.
        // Membership is checked against what the current token proved, so a
        // caller cannot request an organisation the user does not hold.
        if (!isZitadelAuthEnabled()) {
          throw new Error('Organization switching needs the Zitadel provider')
        }
        const known = get().memberships.some((m) => m.orgId === orgId)
        if (!known) {
          throw new Error('Not a member of that organization')
        }
        await clearTenantClientState()
        await get().loginWithIdentityProvider(orgId)
      },

      logout: async () => {
        const external = externalAuth()
        const currentToken = get().token
        if (!external) {
          const revokeRequest = apiClient.authService.logout?.(currentToken)
          if (revokeRequest) void revokeRequest.catch((error) => { console.error('Token revoke failed:', error) })
        }
        applyToken(null)
        try {
          localStorage.removeItem('bijmantra-auth')
        } catch {
          // localStorage may not be available
        }
        set({
          user: null,
          token: null,
          isAuthenticated: false,
          error: null,
          memberships: [],
          activeOrgId: null,
        })
        await clearTenantClientState()

        if (external) {
          try {
            await external.logout()
          } catch {
            external.clear()
          }
        }
      },

      clearError: () => set({ error: null }),

      validateToken: async () => {
        const external = externalAuth()
        if (external) {
          await get().initializeAuth()
          const isValid = await external.validate()
          if (isValid === false) {
            await clearTenantClientState()
            applyToken(null)
            set({
              user: null,
              token: null,
              isAuthenticated: false,
            })
          }
          return isValid === true
        }

        const token = get().token
        if (!token) {
          set({ isAuthenticated: false })
          return false
        }
        
        const isValid = await apiClient.validateToken()
        if (!isValid) {
          await clearTenantClientState()
          applyToken(null)
          set({
            user: null,
            token: null,
            isAuthenticated: false,
          })
        }
        return isValid
      },
    }),
    {
      name: 'bijmantra-auth',
      storage: createJSONStorage(() => localStorage),
      partialize: (state) => ({
        // External IdP tokens live in the provider session, never localStorage.
        token: state.authProvider === 'local' ? state.token : null,
        user: state.authProvider === 'local' ? state.user : null,
      }),
      merge: (persistedState, currentState) => {
        const persisted = persistedState as Partial<AuthState> | undefined
        const isExternal = AUTH_PROVIDER !== 'local'
        const persistedToken = isExternal || typeof persisted?.token !== 'string'
          ? null
          : persisted.token
        const token = isExternal ? null : persistedToken || currentState.token || null
        const user = isExternal ? null : token ? (persisted?.user ?? currentState.user) : null

        if (isExternal) {
          applyToken(null)
        } else if (token) {
          applyToken(token)
        }

        return {
          ...currentState,
          ...persisted,
          token,
          user,
          isAuthenticated: Boolean(token),
          isAuthInitialized: AUTH_PROVIDER === 'local',
          isLoading: false,
          error: null,
        }
      },
      onRehydrateStorage: () => () => {
        // This callback fires when rehydration completes
        // Set _hasHydrated directly on the store
        useAuthStore.setState({ _hasHydrated: true })
      },
    }
  )
)

// Selector for hydration state
export const useAuthHydrated = () => {
  return useAuthStore((state) => state._hasHydrated)
}

export const useHydratedSuperuserQueryAccess = () => {
  const hasHydrated = useAuthHydrated()
  const isAuthenticated = useAuthStore((state) => state.isAuthenticated)
  const isSuperuser = useAuthStore((state) => state.user?.is_superuser ?? false)

  return hasHydrated && isAuthenticated && isSuperuser
}

// Ensure hydration flag is set even if onRehydrateStorage doesn't fire
// This handles edge cases like empty localStorage or SSR
if (typeof window !== 'undefined') {
  // Use requestAnimationFrame to ensure we're after React's first render cycle
  // and after Zustand's synchronous hydration attempt
  const ensureHydrated = () => {
    const state = useAuthStore.getState()
    if (!state._hasHydrated) {
      useAuthStore.setState({ _hasHydrated: true })
    }
  }
  
  // Try multiple timing strategies to catch hydration
  // 1. Microtask (Promise.resolve) - fires after current execution
  Promise.resolve().then(ensureHydrated)
  
  // 2. requestAnimationFrame - fires before next paint
  requestAnimationFrame(ensureHydrated)
  
  // 3. setTimeout 0 - fires after current event loop
  setTimeout(ensureHydrated, 0)

  // Listen for unauthorized events from API client to sync state
  window.addEventListener('auth:unauthorized', () => {
    const state = useAuthStore.getState()
    // Only logout if currently authenticated to avoid loops
    if (state.isAuthenticated) {
      console.debug('Auth store: Received unauthorized event, logging out')
      void state.logout()
      // Force reload to clear any stale state
      window.location.href = '/login'
    }
  })
}
