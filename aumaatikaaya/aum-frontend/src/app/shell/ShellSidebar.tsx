/**
 * ShellSidebar — Context-aware sidebar for Web-OS shell mode.
 * 
 * Navigation is derived from the canonical workspace navigation tree.
 * 
 * Auto-detects the current division from the active route, then shows
 * only that division's sections in a slim collapsible sidebar.
 * 
 * When no app route is active (on desktop/home), shows all division icons
 * in collapsed mode for quick access.
 * 
 * This replaces:
 *   - Mahasarthi.tsx (old gateway sidebar)
 *   - MahasarthiNav.tsx (navigation content wrapper)
 *   - MahasarthiKshetra.tsx (workspace switcher dropdown)
 *   - The conditional sidebar hiding in Layout.tsx
 * 
 * Validates: Requirements 9.2, 9.4
 */

import { useState, useMemo } from 'react'
import { useMediaQuery } from '@/shared/hooks/useMediaQuery'
import { Link, useLocation } from 'react-router-dom'
import { cn } from '@/shared/lib/utils'
import { useSystemStore } from '@/platform/compute/systemStore'
import { useCapabilityAccessStore } from '@/platform/auth/capabilityAccessStore'
import { filterNavigationTreeByCapabilityAccess } from '@/platform/workspace/capability-navigation'
import { navigationTree } from '@/platform/workspace/navigation-source'
import {
  type SidebarMenuItem,
  findNavigationNodeByPath,
  generateSidebarFromNavigation,
} from '@/platform/workspace/navigation-derived'
import {
  ChevronDown,
  ChevronRight,
  PanelLeftClose,
  PanelLeftOpen,
} from 'lucide-react'
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from '@/components/ui/tooltip'
import { getNavIcon } from '@/app/shell/navigationIcons'

// ============================================================================
// Icon helper (delegates to shared navigationIcons)
// ============================================================================

const getIcon = getNavIcon

// Division gradient colors
const divisionGradients: Record<string, string> = {
  'seed-bank': 'from-amber-500 to-amber-600',
  'environment': 'from-blue-500 to-blue-600',
  'sun-earth-systems': 'from-amber-500 to-orange-500',
  'sensor-networks': 'from-teal-500 to-emerald-600',
  'seed-operations': 'from-blue-500 to-indigo-600',
  'seed-commerce': 'from-indigo-500 to-purple-500',
  'commercial': 'from-indigo-500 to-purple-500',
  'space-research': 'from-violet-500 to-purple-500',
  'integrations': 'from-slate-500 to-slate-600',
  'knowledge': 'from-pink-500 to-rose-500',
  'tools': 'from-slate-500 to-slate-600',
  'settings': 'from-stone-500 to-stone-600',
  'home': 'from-blue-500 to-cyan-500',
}

// ============================================================================
// Sidebar Subgroup (Section with items)
// ============================================================================

function SidebarSection({
  section,
  activeSectionId,
  activePageId,
  onNavigate,
}: {
  section: SidebarMenuItem
  activeSectionId?: string
  activePageId?: string
  onNavigate?: () => void
}) {
  const sectionPath = section.path
  const hasItems = section.children && section.children.length > 0
  const sectionId = `sidebar-section-${section.id}`
  const isActive = section.id === activeSectionId

  // Expand on entry, while allowing manual collapse within the current section.
  const activeGroup = Boolean(isActive && hasItems)
  const [wasActive, setWasActive] = useState(activeGroup)
  const [isOpen, setIsOpen] = useState(activeGroup)
  if (wasActive !== activeGroup) {
    setWasActive(activeGroup)
    if (activeGroup) setIsOpen(true)
  }

  if (!hasItems) {
    return (
      <Link
        to={sectionPath}
        onClick={onNavigate}
        aria-current={isActive ? 'page' : undefined}
        className={cn(
          'flex items-center gap-2 rounded-xl px-3 py-2 text-[13px] transition-all duration-200',
          isActive
            ? 'bg-[linear-gradient(135deg,hsl(var(--primary)/0.12),hsl(var(--app-shell-radiance)/0.12))] text-prakruti-patta-dark dark:text-prakruti-patta-light font-medium'
            : 'text-shell-muted hover:bg-[hsl(var(--accent))] hover:text-shell'
        )}
      >
        <span className="truncate">{section.label}</span>
      </Link>
    )
  }

  return (
    <div>
      <button
        onClick={() => setIsOpen(!isOpen)}
        aria-expanded={isOpen}
        aria-controls={sectionId}
        aria-current={isActive ? 'location' : undefined}
        className={cn(
          'w-full flex items-center gap-2 rounded-xl px-3 py-2 text-left text-[13px] transition-all duration-200',
          isActive
            ? 'bg-[hsl(var(--accent)/0.5)] text-prakruti-patta-dark dark:text-prakruti-patta-light font-medium'
            : 'text-shell-muted hover:bg-[hsl(var(--accent))] hover:text-shell'
        )}
      >
        {isOpen ? (
          <ChevronDown className="w-3 h-3 flex-shrink-0 opacity-50" />
        ) : (
          <ChevronRight className="w-3 h-3 flex-shrink-0 opacity-50" />
        )}
        <span className="truncate flex-1">{section.label}</span>
        <span className="text-shell-muted text-[10px]">{section.children!.length}</span>
      </button>

      <div id={sectionId} hidden={!isOpen} className="border-shell mt-1 ml-4 space-y-1 border-l pl-3">
          {section.children!.map(item => {
            const itemPath = item.path
            const isItemActive = item.id === activePageId

            return (
              <Link
                key={item.id}
                to={itemPath}
                onClick={onNavigate}
                aria-current={isItemActive ? 'page' : undefined}
                className={cn(
                  'flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-xs transition-all duration-200',
                  isItemActive
                    ? 'bg-[linear-gradient(135deg,hsl(var(--primary)/0.1),hsl(var(--app-shell-radiance)/0.12))] text-prakruti-patta-dark dark:text-prakruti-patta-light font-medium'
                    : 'text-shell-muted hover:bg-[hsl(var(--accent))] hover:text-shell'
                )}
              >
                <span className="truncate">{item.label}</span>
              </Link>
            )
          })}
      </div>
    </div>
  )
}

// ============================================================================
// Main Shell Sidebar
// ============================================================================

export function ShellSidebar() {
  const location = useLocation()
  const { sidebarCollapsed, toggleSidebar } = useSystemStore()
  const compact = useMediaQuery('(width < 64rem)')
  const [expandedAt, setExpandedAt] = useState<string | null>(null)
  const collapsed = compact ? expandedAt !== location.key : sidebarCollapsed
  const toggleNavigation = compact
    ? () => setExpandedAt(collapsed ? location.key : null)
    : toggleSidebar
  const capabilityAccessContext = useCapabilityAccessStore((state) => state.accessContext)

  const capabilityNavigationTree = useMemo(
    () => filterNavigationTreeByCapabilityAccess(navigationTree, capabilityAccessContext),
    [capabilityAccessContext]
  )

  const sidebarItems = useMemo(
    () => generateSidebarFromNavigation(capabilityNavigationTree),
    [capabilityNavigationTree]
  )

  const currentNode = useMemo(
    () => findNavigationNodeByPath(location.pathname, capabilityNavigationTree),
    [capabilityNavigationTree, location.pathname]
  )
  const activeDivision = sidebarItems.find(item => item.divisionId === currentNode?.divisionId) || null
  const activeSection = activeDivision?.children?.find(section =>
    section.id === currentNode?.id || section.children?.some(page => page.id === currentNode?.id)
  )
  const activePageId = activeSection?.children?.some(page => page.id === currentNode?.id)
    ? currentNode?.id
    : undefined

  const isDesktopRoute = location.pathname === '/desktop' || location.pathname === '/'

  // ─── Collapsed Mode: Icon rail ───
  if (collapsed) {
    return (
      <TooltipProvider delayDuration={150}>
        <aside aria-label="Collapsed application navigation" className="bg-shell-chrome border-shell flex flex-col w-14 h-full border-r flex-shrink-0">
          {/* Toggle button */}
          <div className="border-shell flex items-center justify-center h-10 border-b">
            <Tooltip>
              <TooltipTrigger asChild>
                <button
                  onClick={toggleNavigation}
                  className="text-shell-muted hover:bg-[hsl(var(--accent))] hover:text-shell rounded-md p-1.5 transition-colors"
                  aria-label="Expand sidebar"
                >
                  <PanelLeftOpen className="w-4 h-4" />
                </button>
              </TooltipTrigger>
              <TooltipContent side="right" className="text-xs">Expand sidebar</TooltipContent>
            </Tooltip>
          </div>

          {/* Division icons */}
          <nav aria-label="Applications" className="flex-1 overflow-y-auto py-2 px-1.5 space-y-1">
            {sidebarItems.map(division => {
              const Icon = getIcon(division.icon || '')
              const isActive = activeDivision?.id === division.id
              const gradient = divisionGradients[division.divisionId || division.id] || 'from-slate-500 to-slate-600'

              return (
                <Tooltip key={division.id}>
                  <TooltipTrigger asChild>
                    <Link
                      to={division.path}
                      className={cn(
                        'w-full flex items-center justify-center p-2.5 rounded-lg transition-all duration-200',
                        isActive
                          ? `bg-gradient-to-br ${gradient} text-white shadow-sm`
                          : 'text-shell-muted hover:bg-[hsl(var(--accent))]'
                      )}
                      aria-label={division.label}
                      aria-current={isActive ? 'location' : undefined}
                    >
                      <Icon className="w-4.5 h-4.5" />
                    </Link>
                  </TooltipTrigger>
                  <TooltipContent side="right" className="text-xs">
                    <span className="font-medium">{division.label}</span>
                  </TooltipContent>
                </Tooltip>
              )
            })}
          </nav>
        </aside>
      </TooltipProvider>
    )
  }

  // ─── Expanded Mode: Full sidebar ───
  return (
    <aside aria-label="Application navigation" className="bg-shell-chrome border-shell flex flex-col w-60 h-full border-r flex-shrink-0 max-lg:absolute max-lg:inset-y-0 max-lg:left-0 max-lg:z-30 max-lg:shadow-xl">
      {/* Header with collapse toggle */}
      <div className="border-shell flex items-center justify-between h-10 px-3 border-b flex-shrink-0">
        {activeDivision ? (
          <div className="flex items-center gap-2 min-w-0">
            {(() => {
              const Icon = getIcon(activeDivision.icon || '')
              return <Icon className="text-prakruti-patta dark:text-prakruti-patta-light w-4 h-4 flex-shrink-0" />
            })()}
            <span className="text-shell text-sm font-semibold truncate">
              {activeDivision.label}
            </span>
          </div>
        ) : (
          <span className="text-shell-muted text-xs font-semibold uppercase tracking-[0.2em]">
            All Modules
          </span>
        )}
        <button
          type="button"
          onClick={toggleNavigation}
          className="text-shell-muted hover:bg-[hsl(var(--accent))] hover:text-shell rounded-xl p-1.5 transition-colors flex-shrink-0"
          aria-label="Collapse sidebar"
        >
          <PanelLeftClose className="w-4 h-4" />
        </button>
      </div>

      {/* Navigation content */}
      <nav aria-label={activeDivision ? `${activeDivision.label} sections` : 'Applications'} className="flex-1 overflow-y-auto py-2 px-2">
        {activeDivision && activeDivision.children && activeDivision.children.length > 0 ? (
          <div className="space-y-1">
            {activeDivision.flatten ? (
              <>
                <div className="px-3 pb-1 pt-2 text-[10px] font-semibold uppercase tracking-[0.2em] text-shell-muted">
                  Pages
                </div>
                {activeDivision.children.flatMap(section => section.children || []).map(item => (
                  <Link
                    key={item.id}
                    to={item.path}
                    className={cn(
                      'w-full flex items-center gap-2 rounded-lg px-3 py-1.5 text-sm transition-colors',
                      activePageId === item.id
                        ? 'bg-[hsl(var(--accent))] text-shell font-medium'
                        : 'text-shell-muted hover:bg-[hsl(var(--accent))] hover:text-shell'
                    )}
                  >
                    <span className="truncate">{item.label}</span>
                  </Link>
                ))}
              </>
            ) : (
              <>
                <div className="px-3 pb-1 pt-2 text-[10px] font-semibold uppercase tracking-[0.2em] text-shell-muted">
                  Sections
                </div>
                {activeDivision.children.map(section => (
                  <SidebarSection
                    key={section.id}
                    section={section}
                    activeSectionId={activeSection?.id}
                    activePageId={activePageId}
                  />
                ))}
              </>
            )}
          </div>
        ) : isDesktopRoute || !activeDivision ? (
          // On desktop/home or unmatched route: show all divisions as compact list
          <div className="space-y-0.5">
            {sidebarItems.map(division => {
              const Icon = getIcon(division.icon || '')
              const isActive = activeDivision?.id === division.id
              const gradient = divisionGradients[division.divisionId || division.id] || 'from-slate-500 to-slate-600'

              return (
                <Link
                  key={division.id}
                  to={division.path}
                  className={cn(
                    'w-full flex items-center gap-3 rounded-2xl px-3 py-2.5 text-left transition-all duration-200',
                    isActive
                      ? `bg-gradient-to-r ${gradient} text-white shadow-sm`
                      : 'text-shell-muted hover:bg-[hsl(var(--accent))] hover:text-shell'
                  )}
                  aria-current={isActive ? 'location' : undefined}
                >
                  <Icon className="w-4 h-4 flex-shrink-0" />
                  <div className="min-w-0">
                    <div className="text-sm font-medium truncate">{division.label}</div>
                    <div className="text-[11px] opacity-60 truncate">{division.description}</div>
                  </div>
                </Link>
              )
            })}
          </div>
        ) : (
          // Division with no sections — just show a link to the division overview
          <Link
            to={activeDivision.path}
            className="flex items-center gap-2 px-3 py-2 text-sm text-emerald-700 dark:text-emerald-300 font-medium rounded-lg bg-emerald-500/10 dark:bg-emerald-500/15"
          >
            Overview
          </Link>
        )}
      </nav>
    </aside>
  )
}

export default ShellSidebar
