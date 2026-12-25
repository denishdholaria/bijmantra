/**
 * Mahasarthi Strata Component
 * 
 * New Generation "Web-OS" App Launcher.
 * Features a folder-based navigation structure, glassmorphism, and infinite scalability.
 */

import { useState, useMemo, useEffect, useRef, type ComponentType } from 'react';
import { useNavigate, useLocation } from 'react-router-dom';
import { motion, AnimatePresence } from 'framer-motion';
import { cn } from '@/shared/lib/utils';
import {
  evaluateCapabilityNavigationNode,
  useDivisionRegistry,
  type CapabilityAccessContext,
  type Division,
  type DivisionSection,
} from '@/platform/workspace';
import { useCapabilityAccessStore } from '@/platform/auth/capabilityAccessStore';
import { futureDivisions } from './futureDivisions';
import { SHELL_DESKTOP_ROUTES } from '@/app/shell/shellNavigationResolver';
import { StrataFolder, type StrataItem } from './StrataFolder';
import { createAppRoutes } from '@/app/routing';
import { collectRoutePaths, isPathAvailable } from '@/platform/workspace/routeAvailability';
import {
  Activity, Archive, ArrowLeftRight, BadgeDollarSign, BarChart3, Beaker, Beef, Book, BookOpen,
  Bot, Boxes, Brain, Bug, Building2, Calculator, Calendar, CaseSensitive, CheckSquare,
  ClipboardCheck, ClipboardList, CloudSun, Code, Cpu, Database, Dna, DollarSign, Droplets, Eye,
  Factory, FileCheck, FileText, Fish, FlaskConical, GitMerge, Globe, GraduationCap, Heart,
  HelpCircle, Home, LayoutDashboard, LayoutGrid, Leaf, LineChart, Map, MessageSquare,
  Microscope, MoundShovel, Mountain, Network, Orbit, Package, Plane, Plug, QrCode, Radio,
  RefreshCw, Rocket, Search, Settings, Shield, Sprout, SquareSparkles, Sun, Target, TestTube2,
  TrendingUp, Truck, Users, Warehouse, Wheat, Wrench, X, Zap,
  type LucideProps
} from 'lucide-react';
import { useSystemStore } from '@/platform/compute/systemStore';

// ============================================================================
// Icon Mapping
// ============================================================================

const divisionIcons: Record<string, ComponentType<LucideProps>> = {
  Seedling: Sprout,
  Activity, Archive, ArrowLeftRight, BadgeDollarSign, BarChart3, Beaker, Beef, Book, BookOpen,
  Bot, Boxes, Brain, Bug, Building2, Calculator, Calendar, CaseSensitive, CheckSquare,
  ClipboardCheck, ClipboardList, CloudSun, Code, Cpu, Database, Dna, DollarSign, Droplets, Eye,
  Factory, FileCheck, FileText, Fish, FlaskConical, GitMerge, Globe, GraduationCap, Heart,
  HelpCircle, Home, LayoutDashboard, Leaf, LineChart, Map, MessageSquare, Microscope,
  MoundShovel, Mountain, Network, Orbit, Package, Plane, Plug, QrCode, Radio, RefreshCw,
  Rocket, Settings, Shield, Sprout, SquareSparkles, Sun, Target, TestTube2, TrendingUp, Truck,
  Users, Warehouse, Wheat, Wrench, Zap,
};

function getIcon(iconName: string): ComponentType<LucideProps> {
  return divisionIcons[iconName] || Sprout;
}

// ============================================================================
// Types
// ============================================================================

interface MahasarthiStrataProps {
  isOpen: boolean;
  onClose: () => void;
  onNavigate?: () => void;
  isMobile?: boolean;
}

type NavigationLevel = {
  id: string;
  title: string;
  items: StrataItem[];
  divisionId?: string;
  sectionId?: string;
  roadmapItems?: StrataItem[];
  roadmapTitle?: string;
  roadmapDescription?: string;
  icon?: ComponentType<LucideProps>;
};

const SOON_BADGE_COLOR = 'bg-purple-100 text-purple-600 dark:bg-purple-900/30 dark:text-purple-300';

/** A division counts as live when its landing route or any descendant resolves. */
function divisionHasLiveRoute(division: Division, isAvailable: (path: string) => boolean): boolean {
  if (isAvailable(division.route)) return true;
  return (division.sections ?? []).some((section) => {
    const sectionPath = resolveDivisionRoute(division.route, section.route, section.isAbsolute);
    if (!section.items) return isAvailable(sectionPath);
    return section.items.some((item) =>
      isAvailable(resolveDivisionRoute(division.route, item.route, item.isAbsolute)),
    ) || isAvailable(sectionPath);
  });
}

function resolveDivisionRoute(divisionRoute: string, route: string, isAbsolute?: boolean): string {
  return isAbsolute ? route : `${divisionRoute}${route}`;
}

function isCapabilityPathAllowed(
  context: CapabilityAccessContext,
  node: {
    id: string;
    label: string;
    path: string;
    requiredPermissions?: string[];
  },
): boolean {
  return evaluateCapabilityNavigationNode(node, context).allowed;
}

function filterDivisionByCapabilityAccess(
  division: Division,
  context: CapabilityAccessContext,
): Division | null {
  if (!isCapabilityPathAllowed(context, {
    id: division.id,
    label: division.name,
    path: division.route,
    requiredPermissions: division.requiredPermissions,
  })) {
    return null;
  }

  const sections = division.sections?.flatMap((section): DivisionSection[] => {
    const sectionPath = resolveDivisionRoute(division.route, section.route, section.isAbsolute);

    if (section.items) {
      const items = section.items.filter(item => {
        const itemPath = resolveDivisionRoute(division.route, item.route, item.isAbsolute);
        return isCapabilityPathAllowed(context, {
          id: item.id,
          label: item.name,
          path: itemPath,
        });
      });

      if (items.length === 0) {
        return [];
      }

      return [{ ...section, items }];
    }

    if (!isCapabilityPathAllowed(context, {
      id: section.id,
      label: section.name,
      path: sectionPath,
    })) {
      return [];
    }

    return [section];
  });

  return {
    ...division,
    sections,
  };
}

// ============================================================================
// Component
// ============================================================================

export function MahasarthiStrata({ isOpen, onClose, onNavigate, isMobile = false }: MahasarthiStrataProps) {
  const navigate = useNavigate();
  const location = useLocation();
  const { navigableDivisions } = useDivisionRegistry();
  const capabilityAccessContext = useCapabilityAccessStore((state) => state.accessContext);
  const openDesktopTool = useSystemStore((state) => state.openDesktopTool);
  const isDesktopRoute = SHELL_DESKTOP_ROUTES.has(location.pathname);

  const [searchQuery, setSearchQuery] = useState('');
  const [navigationStack, setNavigationStack] = useState<NavigationLevel[]>([]);
  const [tooltipBoundary, setTooltipBoundary] = useState<HTMLDivElement | null>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);

  const accessibleNavigableDivisions = useMemo(
    () => navigableDivisions.flatMap(division => {
      const filtered = filterDivisionByCapabilityAccess(division, capabilityAccessContext);
      return filtered ? [filtered] : [];
    }),
    [capabilityAccessContext, navigableDivisions],
  );

  // Focus search input when opened
  useEffect(() => {
    if (isOpen) {
      // Small delay to allow animation to start
      requestAnimationFrame(() => {
        searchInputRef.current?.focus();
      });
    } else {
      // Reset state on close
      setTimeout(() => {
        setSearchQuery('');
        setNavigationStack([]);
      }, 300);
    }
  }, [isOpen]);

  // Handle keyboard shortcuts
  useEffect(() => {
    if (!isOpen) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        if (searchQuery) {
          setSearchQuery('');
        } else if (navigationStack.length > 0) {
          setNavigationStack(prev => prev.slice(0, -1));
        } else {
          onClose();
        }
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [isOpen, searchQuery, navigationStack, onClose]);

  // Router is the truth: a path is live iff it matches a registered route.
  // Promotion = adding the route; the menu re-sorts automatically.
  const availablePaths = useMemo(() => collectRoutePaths(createAppRoutes()), []);
  const isAvailable = useMemo(
    () => (path: string | undefined) => isPathAvailable(path, availablePaths),
    [availablePaths],
  );
  // File System / Editor desktop workbench tools removed from the UI.
  // The workbench relied on browser local-file access (File System Access API)
  // and the Monaco code editor, which are no longer exposed to users.
  const desktopUtilityItems = useMemo<StrataItem[]>(() => [], [isDesktopRoute]);
  // 1. Build Root Items — working divisions on top, roadmap below the divider.
  const { rootItems, rootRoadmapItems } = useMemo<{
    rootItems: StrataItem[];
    rootRoadmapItems: StrataItem[];
  }>(() => {
    const live: StrataItem[] = [];
    const roadmap: StrataItem[] = [];

    for (const div of accessibleNavigableDivisions) {
      // Skip roadmap duplicates: a future id that already shipped as a division.
      if (futureDivisions.some(f => f.id === div.id)) continue;
      const entry: StrataItem = {
        id: div.id,
        label: div.name,
        icon: getIcon(div.icon),
        type: 'folder',
        folderKind: 'division',
        parentDivisionId: div.id,
        description: div.description,
        badge: div.status === 'preview' ? 'Preview' : undefined,
      };
      if (divisionHasLiveRoute(div, isAvailable)) {
        live.push(entry);
      } else {
        roadmap.push({
          ...entry,
          badge: 'Soon',
          badgeColor: SOON_BADGE_COLOR,
          disabled: true,
          disabledReason: `${div.name} is planned — no live route yet`,
        });
      }
    }

    // Future/Planned never navigate: no registered route, so disabled by construction.
    // Guard with isAvailable anyway so a shipped route auto-promotes to the top.
    for (const div of futureDivisions) {
      if (accessibleNavigableDivisions.some(d => d.id === div.id)) continue;
      if (isAvailable(div.route)) {
        live.push({
          id: div.id,
          label: div.name,
          icon: getIcon(div.icon),
          type: 'link',
          path: div.route,
          badge: 'Preview',
          description: div.description,
        });
        continue;
      }
      const timeline = 'timeline' in div && typeof div.timeline === 'string' ? ` · ${div.timeline}` : '';
      roadmap.push({
        id: div.id,
        label: div.name,
        icon: getIcon(div.icon),
        type: 'link',
        path: div.route,
        description: `${div.description}${timeline}`,
        badge: 'Soon',
        badgeColor: SOON_BADGE_COLOR,
        disabled: true,
        disabledReason: `${div.name} is on the roadmap${timeline} — not yet available`,
      });
    }

    return { rootItems: [...live, ...desktopUtilityItems], rootRoadmapItems: roadmap };
  }, [accessibleNavigableDivisions, desktopUtilityItems, isAvailable]);

  // 2. Prepare Current View Data
  const currentView = useMemo<NavigationLevel>(() => {
    if (navigationStack.length > 0) {
      return navigationStack[navigationStack.length - 1];
    }

    // Root View — live apps first, roadmap after the divider.
    return {
      id: 'root',
      title: 'Apps',
      items: rootItems,
      roadmapItems: rootRoadmapItems,
      roadmapDescription: 'Planned modules with no live route yet. They stay below the line and never navigate.',
      icon: LayoutGrid
    };
  }, [navigationStack, rootItems, rootRoadmapItems]);

  // 3. Search Features — live results first, roadmap results badged + disabled.
  const { filteredItems, filteredRoadmapItems } = useMemo<{
    filteredItems: StrataItem[];
    filteredRoadmapItems: StrataItem[];
  }>(() => {
    if (!searchQuery.trim()) return { filteredItems: [], filteredRoadmapItems: [] };

    // Flatten everything for search
    const allSearchable: StrataItem[] = [];

    accessibleNavigableDivisions.forEach(div => {
      // Add division itself (roadmap divisions are disabled, never navigate)
      const divisionLive = divisionHasLiveRoute(div, isAvailable);
      allSearchable.push({
        id: div.id,
        label: div.name,
        icon: getIcon(div.icon),
        type: 'folder',
        folderKind: 'division',
        parentDivisionId: div.id,
        description: div.description,
        ...(divisionLive ? {} : {
          badge: 'Soon',
          badgeColor: SOON_BADGE_COLOR,
          disabled: true,
          disabledReason: `${div.name} is planned — no live route yet`,
        }),
      });

      // Add sections/pages
      div.sections?.forEach(section => {
        const sectionIcon = getIcon(section.icon || div.icon);

        if (section.items) {
          const sectionPath = resolveDivisionRoute(div.route, section.route, section.isAbsolute);
          const sectionLive =
            isAvailable(sectionPath) ||
            section.items.some(item =>
              isAvailable(resolveDivisionRoute(div.route, item.route, item.isAbsolute)),
            );
          // It's a folder
          allSearchable.push({
            id: `${div.id}-${section.id}`,
            label: section.name,
            icon: sectionIcon,
            type: 'folder',
            folderKind: 'section',
            parentDivisionId: div.id,
            sectionId: section.id,
            description: `In ${div.name}`,
            ...(sectionLive ? {} : {
              badge: 'Soon',
              badgeColor: SOON_BADGE_COLOR,
              disabled: true,
              disabledReason: `${section.name} is planned — no live route yet`,
            }),
          });

          // Add items
          section.items.forEach(item => {
            const itemPath = resolveDivisionRoute(div.route, item.route, item.isAbsolute);
            const live = isAvailable(itemPath);
            allSearchable.push({
              id: item.id,
              label: item.name,
              icon: item.icon ? getIcon(item.icon) : sectionIcon,
              type: 'link',
              path: itemPath,
              description: `${div.name} > ${section.name}`,
              ...(live ? {} : {
                badge: 'Soon',
                badgeColor: SOON_BADGE_COLOR,
                disabled: true,
                disabledReason: `${item.name} is planned — no live route yet`,
              }),
            });
          });
        } else {
          // Standalone section link
          const path = resolveDivisionRoute(div.route, section.route, section.isAbsolute);
          const live = isAvailable(path);
          allSearchable.push({
            id: section.id,
            label: section.name,
            icon: sectionIcon,
            type: 'link',
            path: path,
            description: `In ${div.name}`,
            ...(live ? {} : {
              badge: 'Soon',
              badgeColor: SOON_BADGE_COLOR,
              disabled: true,
              disabledReason: `${section.name} is planned — no live route yet`,
            }),
          });
        }
      });
    });

    allSearchable.push(...desktopUtilityItems);

    const q = searchQuery.toLowerCase();
    const matched = allSearchable.filter(item =>
      item.label.toLowerCase().includes(q) ||
      item.description?.toLowerCase().includes(q)
    );
    return {
      filteredItems: matched.filter(i => !i.disabled).slice(0, 20),
      filteredRoadmapItems: matched.filter(i => i.disabled).slice(0, 20),
    };
  }, [searchQuery, accessibleNavigableDivisions, desktopUtilityItems, isAvailable]);

  // Action Handlers — disabled (roadmap) entries never navigate.
  const handleDesktopToolOpen = (tool: 'filesystem' | 'editor') => {
    openDesktopTool(tool);
    onClose();
    onNavigate?.();
  };

  const handleItemClick = (item: StrataItem) => {
    if (item.disabled) return;

    if (item.action) {
      handleDesktopToolOpen(item.action);
      return;
    }

    if (item.type === 'link' && item.path) {
      // Dead-click guard: never navigate to an unregistered path.
      if (!isAvailable(item.path)) return;
      navigate(item.path);

      onClose();
      onNavigate?.();
      return;
    }

    if (item.type === 'folder') {
      setSearchQuery('')

      const division = item.folderKind === 'division'
        ? accessibleNavigableDivisions.find(d => d.id === item.parentDivisionId)
        : undefined
      if (division) {
        // Entered a Division -> live sections on top, roadmap sections below.
        const liveSections: StrataItem[] = [];
        const roadmapSections: StrataItem[] = [];
        const hasSingleOverviewSection = division.sections?.length === 1;
        for (const sec of division.sections ?? []) {
          const sectionPath = resolveDivisionRoute(division.route, sec.route, sec.isAbsolute);
          if (!sec.items) {
            const entry: StrataItem = {
              id: sec.id,
              label: sec.name,
              icon: getIcon(sec.icon || division.icon),
              type: 'link',
              path: sectionPath,
              description: sec.description,
            };
            (isAvailable(sectionPath) ? liveSections : roadmapSections).push(
              isAvailable(sectionPath) ? entry : {
                ...entry,
                badge: 'Soon',
                badgeColor: SOON_BADGE_COLOR,
                disabled: true,
                disabledReason: `${sec.name} is planned — no live route yet`,
              },
            );
            continue;
          }
          const liveChildren = (sec.items ?? []).filter(sub =>
            isAvailable(resolveDivisionRoute(division.route, sub.route, sub.isAbsolute)),
          );
          if (
            hasSingleOverviewSection &&
            sec.name.trim().toLowerCase() === division.name.trim().toLowerCase() &&
            sectionPath === division.route
          ) {
            for (const sub of sec.items ?? []) {
              const path = resolveDivisionRoute(division.route, sub.route, sub.isAbsolute);
              const entry: StrataItem = {
                id: sub.id,
                label: sub.name,
                icon: getIcon(sub.icon || sec.icon || division.icon),
                type: 'link',
                path,
              };
              (isAvailable(path) ? liveSections : roadmapSections).push(
                isAvailable(path) ? entry : {
                  ...entry,
                  badge: 'Soon',
                  badgeColor: SOON_BADGE_COLOR,
                  disabled: true,
                  disabledReason: `${sub.name} is planned — no live route yet`,
                },
              );
            }
            continue;
          }
          const hasLiveChild = liveChildren.length > 0 || isAvailable(sectionPath);
          const entry: StrataItem = {
            id: sec.id,
            label: sec.name,
            icon: getIcon(sec.icon || division.icon),
            type: 'folder',
            folderKind: 'section',
            parentDivisionId: division.id,
            sectionId: sec.id,
            description: sec.description,
          };
          (hasLiveChild ? liveSections : roadmapSections).push(
            hasLiveChild ? entry : {
              ...entry,
              badge: 'Soon',
              badgeColor: SOON_BADGE_COLOR,
              disabled: true,
              disabledReason: `${sec.name} is planned — no live route yet`,
            },
          );
        }

        setNavigationStack(prev => [...prev, {
          id: `division:${division.id}`,
          title: division.name,
          divisionId: division.id,
          items: liveSections,
          roadmapItems: roadmapSections,
          roadmapDescription: roadmapSections.length > 0
            ? 'Planned pages in this app with no live route yet.'
            : undefined,
          icon: getIcon(division.icon)
        }]);
        return;
      }

      const currentDivision = accessibleNavigableDivisions.find(
        division => division.id === item.parentDivisionId,
      )

      if (currentDivision) {
        const section = currentDivision.sections?.find(s => s.id === item.sectionId);
        if (section && section.items) {
          const liveSubs: StrataItem[] = [];
          const roadmapSubs: StrataItem[] = [];
          for (const sub of section.items) {
            const subPath = resolveDivisionRoute(currentDivision.route, sub.route, sub.isAbsolute);
            const entry: StrataItem = {
              id: sub.id,
              label: sub.name,
              icon: getIcon(sub.icon || section.icon || currentDivision.icon),
              type: 'link',
              path: subPath,
            };
            (isAvailable(subPath) ? liveSubs : roadmapSubs).push(
              isAvailable(subPath) ? entry : {
                ...entry,
                badge: 'Soon',
                badgeColor: SOON_BADGE_COLOR,
                disabled: true,
                disabledReason: `${sub.name} is planned — no live route yet`,
              },
            );
          }

          setNavigationStack(prev => [...prev, {
            id: `section:${currentDivision.id}:${section.id}`,
            title: section.name,
            divisionId: currentDivision.id,
            sectionId: section.id,
            items: liveSubs,
            roadmapItems: roadmapSubs,
            roadmapDescription: roadmapSubs.length > 0
              ? 'Planned pages with no live route yet.'
              : undefined,
            icon: getIcon(section.icon || currentDivision.icon)
          }]);
        }
      }
    }
  };

  const handleBack = () => {
    setNavigationStack(prev => prev.slice(0, -1));
  };

  if (!isOpen) return null;

  return (
    <>
      <div
        className="fixed inset-0 bg-slate-900/60 backdrop-blur-sm z-50 transition-opacity"
        onClick={onClose}
        aria-hidden="true"
      />

      <div className={cn(
        "fixed z-50 overflow-hidden shadow-2xl transition-all duration-300 ease-out",
        isMobile
          ? "inset-x-0 bottom-0 h-[85vh] rounded-t-3xl bg-slate-50 dark:bg-slate-900"
          : "inset-0 md:inset-x-32 md:inset-y-24 md:max-w-6xl md:mx-auto rounded-3xl bg-slate-50/95 dark:bg-slate-900/95 border border-white/20 ring-1 ring-slate-900/10"
      )}>
        <div className="flex flex-col h-full w-full">
          {/* Top Bar: Search & Controls */}
          <div className="flex-none flex items-center gap-4 p-6 border-b border-slate-200/50 dark:border-slate-800/50 bg-white/50 dark:bg-slate-900/50 backdrop-blur-xl">
            <div className="relative flex-1 max-w-2xl mx-auto w-full group">
              <Search className="absolute left-4 top-1/2 -translate-y-1/2 w-5 h-5 text-slate-400 group-focus-within:text-primary transition-colors" />
              <input
                ref={searchInputRef}
                type="text"
                placeholder="Search apps, pages..."
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                className="w-full pl-12 pr-12 py-3 bg-white dark:bg-slate-800 border border-slate-200 dark:border-slate-700 rounded-2xl shadow-sm text-lg outline-none focus:ring-2 focus:ring-primary/50 focus:border-primary transition-all placeholder:text-slate-400"
              />
              <div className="absolute right-4 top-1/2 -translate-y-1/2 flex items-center gap-2">
                {searchQuery && (
                  <button
                    onClick={() => setSearchQuery('')}
                    className="p-1 hover:bg-slate-100 dark:hover:bg-slate-700 rounded-full"
                  >
                    <X className="w-4 h-4 text-slate-400" />
                  </button>
                )}
                {!isMobile && !searchQuery && (
                  <kbd className="hidden md:inline-flex items-center gap-1 px-2 py-1 bg-slate-100 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 rounded-lg text-xs text-slate-500 font-medium font-mono">
                    <span className="text-xs">ESC</span>
                  </kbd>
                )}
              </div>
            </div>

            <button
              onClick={onClose}
              className="p-2 -mr-2 text-slate-400 hover:text-slate-600 dark:hover:text-slate-200 hover:bg-slate-100 dark:hover:bg-slate-800 rounded-full transition-colors"
            >
              <X className="w-6 h-6" />
            </button>
          </div>

          {/* Main Content Area */}
          <div ref={setTooltipBoundary} className="flex-1 overflow-hidden relative">
            {searchQuery ? (
              // Search Results — live first, roadmap below the line.
              <StrataFolder
                key="search-results"
                title="Search Results"
                icon={Search}
                items={filteredItems}
                roadmapItems={filteredRoadmapItems}
                roadmapDescription="Matching roadmap entries — planned, no live route yet."
                onItemClick={handleItemClick}
                isRoot={true}
                className="bg-transparent"
                description={
                  filteredItems.length === 0 && filteredRoadmapItems.length === 0
                    ? "No results found"
                    : `Found ${filteredItems.length} live${filteredRoadmapItems.length > 0 ? ` + ${filteredRoadmapItems.length} roadmap` : ''}`
                }
              />
            ) : (
              // Browser / Folder View
              <AnimatePresence mode="popLayout" initial={false}>
                <motion.div
                  key={currentView.id}
                  initial={{ opacity: 0, x: navigationStack.length > 0 ? 20 : -20 }}
                  animate={{ opacity: 1, x: 0 }}
                  exit={{ opacity: 0, x: navigationStack.length > 0 ? -20 : 20 }}
                  transition={{ type: "spring", stiffness: 300, damping: 30 }}
                  className="absolute inset-0"
                >
                  <StrataFolder
                    title={currentView.title}
                    icon={currentView.icon}
                    items={currentView.items}
                    roadmapItems={currentView.roadmapItems}
                    roadmapDescription={currentView.roadmapDescription}
                    onItemClick={handleItemClick}
                    onBack={navigationStack.length > 0 ? handleBack : undefined}
                    isRoot={navigationStack.length === 0}
                    launcherMode={navigationStack.length === 0}
                    tooltipBoundary={tooltipBoundary}
                    className="bg-transparent"
                  />
                </motion.div>
              </AnimatePresence>
            )}
          </div>

        </div>
      </div>
    </>
  );
}

export default MahasarthiStrata;
