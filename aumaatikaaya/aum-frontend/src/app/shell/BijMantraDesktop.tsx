import type { ReactNode } from 'react'
import { useCallback, useContext, useEffect, useRef, useState } from 'react'
import { useSystemStore } from '@/platform/compute/systemStore'
import { useAuthStore } from '@/platform/auth/auth'
import { useCapabilityAccessStore } from '@/platform/auth/capabilityAccessStore'
import { Grid3X3 } from 'lucide-react'
import { UNSAFE_NavigationContext, useBeforeUnload, useLocation } from 'react-router-dom'
import { cn } from '@/shared/lib/utils'
import { MahasarthiStrata } from '@/components/navigation/MahasarthiStrata'
// import { Dock } from '@/app/shell/Dock'  // DISABLED — see docs/tasks/20260207.md
import { SystemBar } from '@/app/shell/SystemBar'
import { ShellSidebar } from '@/app/shell/ShellSidebar'
import { RightIconRail } from '@/app/shell/RightIconRail'
import { useRightRailStore } from '@/app/shell/rightRailStore'
import { ContextMenu } from '@/app/shell/ContextMenu'
import { NotificationCenter } from '@/app/shell/NotificationCenter'
import { CommandPalette } from '@/app/shell/CommandPalette'
import { lazy, Suspense } from 'react'
import { ShellSubsystemBoundary } from '@/app/shell/ShellSubsystemBoundary'
import { DesktopWorkbench } from '@/app/shell/DesktopWorkbench'
import { SHELL_DESKTOP_ROUTES } from '@/app/shell/shellNavigationResolver'
import { useShellRouteVisitRecorder } from '@/app/shell/shellRouteVisitRecorder'

const ReevuSidebar = lazy(() =>
  import('@/components/ai/ReevuSidebar').then((m) => ({ default: m.ReevuSidebar }))
)

const AstraSidebar = lazy(() =>
  import('@/platform/ai-runtime/AstraSidebar').then((m) => ({ default: m.AstraSidebar }))
)

/** Full-page REEVU routes use a single scrolling conversation. */
const IMMERSIVE_ROUTES = new Set(['/reevu', '/ai/assistant', '/ai-assistant'])

// ============================================================================
// BijMantraDesktop — Unified Web-OS Shell
// ============================================================================

type BijMantraDesktopProps = {
  children?: ReactNode
  pageFooter?: ReactNode
}

type BlockableNavigator = {
  block?: (blocker: (transition: { retry: () => void }) => void) => () => void
}

export function BijMantraDesktop({ children, pageFooter }: BijMantraDesktopProps) {
  const setIsInShell = useSystemStore((state) => state.setIsInShell)
  const navigationContext = useContext(UNSAFE_NavigationContext)
  const isAuthenticated = useAuthStore((state) => state.isAuthenticated)
  const memberId = useAuthStore((state) => state.user?.id)
  const organizationId = useAuthStore((state) => state.user?.organization_id ?? null)
  const loadCapabilityAccess = useCapabilityAccessStore((state) => state.loadForOrganization)
  const resetCapabilityAccess = useCapabilityAccessStore((state) => state.reset)

  const location = useLocation()
  const isStrataOpen = useSystemStore((state) => state.isStrataOpen)
  const setStrataOpen = useSystemStore((state) => state.setStrataOpen)
  const desktopToolSurface = useSystemStore((state) => state.desktopToolSurface)
  const openDesktopTool = useSystemStore((state) => state.openDesktopTool)
  const closeDesktopTool = useSystemStore((state) => state.closeDesktopTool)
  const [hasUnsavedWorkbenchChanges, setHasUnsavedWorkbenchChanges] = useState(false)
  useShellRouteVisitRecorder()

  const setIsStrataOpen = (open: boolean) => {
    setStrataOpen(open)
  }

  // Mark shell as active
  useEffect(() => {
    setIsInShell(true)
    return () => setIsInShell(false)
  }, [setIsInShell])

  useEffect(() => {
    if (!isAuthenticated || !organizationId) {
      resetCapabilityAccess()
      return
    }

    void loadCapabilityAccess(organizationId)
    return resetCapabilityAccess
  }, [isAuthenticated, loadCapabilityAccess, memberId, organizationId, resetCapabilityAccess])

  // ─── Derived State ───

  const isDesktopRoute = SHELL_DESKTOP_ROUTES.has(location.pathname)
  const isImmersiveRoute = IMMERSIVE_ROUTES.has(location.pathname)
  const agentsOpen = useRightRailStore((state) => state.agentsOpen)
  const setAgentsOpen = useRightRailStore((state) => state.setAgentsOpen)
  // Right icon rail shows in app mode only (mirrors the left sidebar).
  const showRightRail = !isDesktopRoute && !isImmersiveRoute
  const stageRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    const viewport = window.visualViewport
    const stage = stageRef.current
    if (!isImmersiveRoute || !viewport || !stage) return

    // Mobile browsers can shrink only the visual viewport when the keyboard opens.
    const fitToViewport = () => {
      stage.style.height = viewport.scale === 1 ? `${viewport.height}px` : ''
    }
    fitToViewport()
    viewport.addEventListener('resize', fitToViewport)
    return () => {
      viewport.removeEventListener('resize', fitToViewport)
      stage.style.height = ''
    }
  }, [isImmersiveRoute])


  useEffect(() => {
    if (!hasUnsavedWorkbenchChanges) {
      return
    }

    const navigator = navigationContext?.navigator as BlockableNavigator | undefined
    const blocker = navigator?.block?.((transition: { retry: () => void }) => {
      const shouldProceed = window.confirm('Leaving the desktop will discard unsaved changes. Continue?')
      if (!shouldProceed) {
        return
      }

      blocker?.()
      transition.retry()
    })

    return () => {
      blocker?.()
    }
  }, [hasUnsavedWorkbenchChanges, navigationContext])

  useBeforeUnload(
    useCallback(
      (event) => {
        if (!hasUnsavedWorkbenchChanges) {
          return
        }

        event.preventDefault()
        event.returnValue = ''
      },
      [hasUnsavedWorkbenchChanges]
    )
  )

  useEffect(() => {
    if (!isDesktopRoute && desktopToolSurface) {
      closeDesktopTool()
    }
  }, [closeDesktopTool, desktopToolSurface, isDesktopRoute])

  // ─── Context Menu ───
  // NOTE: No global onContextMenu handler here by design.
  // A previous version hijacked every right-click on the shell to show
  // Refresh / Test Notification / System Settings, which blocked the native
  // browser menu (copy, paste, back, reload, inspect, etc.).
  // Those items had no real function, so the shell now leaves right-click
  // alone. The <ContextMenu /> portal below stays mounted so individual
  // components can still open a scoped custom menu where it adds real value.

  // ─── Render ───

  return (
    <div
      ref={stageRef}
      className={cn(
        'app-theme-bridge desktop-stage flex flex-col overflow-hidden text-shell',
        showRightRail && 'md:[--panel-rail:3.5rem] md:[--panel-top:3.5rem]',
        isImmersiveRoute ? 'h-dvh w-full' : 'h-screen w-screen transition-all duration-700 ease-in-out',
      )}
    >
      {/* Portals */}
      <ShellSubsystemBoundary name="ContextMenu" fallback={null}>
        <ContextMenu />
      </ShellSubsystemBoundary>
      <ShellSubsystemBoundary name="NotificationCenter" fallback={null}>
        <NotificationCenter />
      </ShellSubsystemBoundary>
      <ShellSubsystemBoundary name="CommandPalette" fallback={null}>
        <CommandPalette />
      </ShellSubsystemBoundary>

      {/* System Bar (top) */}
      <ShellSubsystemBoundary
        name="SystemBar"
        fallback={(
          <div className="bg-shell-chrome border-shell relative z-50 flex h-14 items-center justify-center border-b px-4 text-xs text-shell-muted backdrop-blur-xl sm:px-6 flex-shrink-0">
            System bar unavailable
          </div>
        )}
      >
        <SystemBar
          onToggleConsole={() => { }} // No-op — console mode removed
          isConsoleOpen={!isDesktopRoute}
          immersive={isImmersiveRoute}
        />
      </ShellSubsystemBoundary>

      {/* Main Area: Sidebar + Content / Desktop */}
      <div className="flex-1 flex min-h-0 relative">





        {/* BijMantra watermark (desktop only) */}
        {isDesktopRoute && (
          <div className="pointer-events-none absolute inset-0 z-0 flex items-center justify-center overflow-hidden">
            <div className="desktop-brand-halo" aria-hidden="true" />
            <div className="desktop-brand-orbit" aria-hidden="true" />
            <div className="desktop-brand-grid" aria-hidden="true" />
            <div className="desktop-brand-focus-frame" aria-hidden="true" />
            <div className="desktop-brand-lockup flex flex-col items-center gap-4">
              <div className="desktop-brand-mark">
                <img src="/logo.png" alt="" className="h-24 w-24 opacity-95 drop-shadow-[0_14px_30px_rgba(0,0,0,0.18)]" />
              </div>
              <div className="text-center">
                <p className="desktop-brand-title text-3xl font-semibold tracking-[0.24em]">BijMantra</p>
                <div className="desktop-brand-divider" aria-hidden="true" />
                <p className="desktop-brand-subtitle mt-2 text-xs uppercase tracking-[0.48em]">Agricultural Intelligence System</p>
              </div>
            </div>
          </div>
        )}

        {isDesktopRoute ? (
          // ─── Desktop Mode: Calm default stage with on-demand tools ───
          <div className="relative z-10 flex min-w-0 flex-1 min-h-0">
            {desktopToolSurface ? (
              <DesktopWorkbench
                surface={desktopToolSurface}
                onClose={closeDesktopTool}
                onOpenSurface={openDesktopTool}
                onDirtyStateChange={setHasUnsavedWorkbenchChanges}
              />
            ) : null}
          </div>
        ) : isImmersiveRoute ? (
          <div className="relative z-10 min-h-0 min-w-0 flex-1 overflow-hidden">
            {children}
          </div>
        ) : (
          // ─── App Mode: Sidebar + Content ───
          <div className="relative z-10 flex min-w-0 flex-1 min-h-0">
            {/* Context sidebar */}
            <ShellSubsystemBoundary
              name="ShellSidebar"
              fallback={<aside className="bg-shell-chrome border-shell w-14 h-full border-r flex-shrink-0" aria-hidden="true" />}
            >
              <ShellSidebar />
            </ShellSubsystemBoundary>

            {/* Page content (rendered by React Router via children) */}
            {pageFooter ? (
              <div className="bg-shell-panel border-shell shadow-shell flex min-w-0 flex-1 flex-col border-l">
                <div className="min-h-0 flex-1 overflow-y-auto">{children}</div>
                {pageFooter}
              </div>
            ) : (
              <div className="bg-shell-panel border-shell shadow-shell min-w-0 flex-1 min-h-0 overflow-y-auto border-l">
                {children}
              </div>
            )}

            {/* Right icon rail (REEVU / Notifications) */}
            <ShellSubsystemBoundary name="RightIconRail" fallback={null}>
              <RightIconRail />
            </ShellSubsystemBoundary>
          </div>
        )}
      </div>

      {/* STRATA Button — hidden on immersive routes to avoid overlap */}
      {!isImmersiveRoute && <button
        type="button"
        onClick={() => setIsStrataOpen(true)}
        className={cn(
          'bg-shell-chrome border-shell shadow-shell fixed bottom-6 left-6 z-30 flex items-center gap-2 rounded-full border px-4 py-2 text-xs font-semibold uppercase tracking-[0.2em] text-shell transition-all duration-200 hover:text-prakruti-patta dark:hover:text-prakruti-patta-light focus-visible:outline focus-visible:outline-2 focus-visible:outline-[hsl(var(--ring))]',
        )}
        aria-label="Open STRATA application launcher"
      >
        <Grid3X3 className="h-4 w-4" />
        STRATA
      </button>}

      {/* Dock (bottom center) — DISABLED: blocks end-of-page content.
         Re-enable when we have a smarter auto-hide or edge-peek strategy.
         See docs/tasks/20260207.md Phase 0. */}
      {/* {!isImmersiveRoute && <Dock />} */}

      {/* STRATA Launcher Overlay */}
      <ShellSubsystemBoundary name="MahasarthiStrata" fallback={null}>
        <MahasarthiStrata isOpen={isStrataOpen} onClose={() => setIsStrataOpen(false)} />
      </ShellSubsystemBoundary>

      {!isImmersiveRoute && (
        <ShellSubsystemBoundary name="ReevuSidebar" fallback={null}>
          <Suspense fallback={null}>
            <ReevuSidebar />
          </Suspense>
        </ShellSubsystemBoundary>
      )}

      {/* Agents panel (ASTRA) — opened from the mobile header */}
      {showRightRail && agentsOpen && (
        <ShellSubsystemBoundary name="AstraSidebar" fallback={null}>
          <Suspense fallback={null}>
            <AstraSidebar
              controlledOpen
              onControlledClose={() => setAgentsOpen(false)}
            />
          </Suspense>
        </ShellSubsystemBoundary>
      )}
    </div>
  )
}
