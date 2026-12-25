import type { LucideIcon } from 'lucide-react';
import type { Division, DivisionSection, DivisionNavItem } from './types';
import { getNavigableDivisions } from './divisions';

/**
 * Universal Navigation Node.
 * Used as the single source of truth for generating routes, sidebars, command palettes, and breadcrumbs.
 */
export interface NavigationNode {
  id: string;
  label: string;
  path: string;
  icon?: string;
  description?: string;
  keywords?: string[];

  // Authorization & visibility
  requiredPermissions?: string[];
  requiredDataScopes?: string[];
  isHidden?: boolean;

  // Hierarchy
  parentPath?: string;
  children?: NavigationNode[];

  // Integration
  divisionId?: string; // Links back to domain ownership

  // Flatten: render pages directly under division (no section level)
  flatten?: boolean;
}

/**
 * Constructs the universal navigation tree from the canonical `divisions.ts` registry.
 * This resolves the duplication between `routes/`, `CommandPalette`, and `ShellSidebar`.
 */
export function buildNavigationTree(): NavigationNode[] {
  return getNavigableDivisions().map(div => {
    const divNode: NavigationNode = {
      id: div.id,
      label: div.name,
      path: div.route,
      icon: div.icon,
      description: div.description,
      requiredPermissions: div.requiredPermissions,
      requiredDataScopes: div.requiredDataScopes,
      divisionId: div.id,
      children: []
    };

    if (div.sections) {
      divNode.children = div.sections.map(sec => {
        const secPath = sec.isAbsolute ? sec.route : `${div.route}${sec.route}`;
        const secNode: NavigationNode = {
          id: sec.id,
          label: sec.name,
          path: secPath,
          icon: sec.icon,
          description: sec.description,
          requiredDataScopes: sec.requiredDataScopes,
          parentPath: div.route,
          divisionId: div.id,
          children: []
        };

        if (sec.items) {
          secNode.children = sec.items.map(item => {
            const itemPath = item.isAbsolute ? item.route : `${div.route}${item.route}`;
            return {
              id: item.id,
              label: item.name,
              path: itemPath,
              icon: item.icon,
              requiredDataScopes: item.requiredDataScopes,
              parentPath: secPath,
              divisionId: div.id
            };
          });
        }

        return secNode;
      });
    }

    // Flatten small divisions (<=8 pages) to depth 2
    const pageCount = (div.sections || []).reduce((sum, sec) => sum + (sec.items?.length || 0), 0);
    divNode.flatten = pageCount <= 8 && pageCount > 0;

    return divNode;
  });
}

export const navigationTree = buildNavigationTree();
