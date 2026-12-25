/**
 * Parashakti Framework - Division Registry Types
 * 
 * Defines the structure for divisions in the Bijmantra platform.
 * Each division is a self-contained feature domain that can be
 * lazy-loaded and enabled/disabled via feature flags.
 */

import { ComponentType, LazyExoticComponent } from 'react';
import type { LucideIcon } from 'lucide-react';

/**
 * Division status indicates the maturity level
 */
export type DivisionStatus = 'active' | 'preview' | 'planned' | 'visionary';

/**
 * Domain Mode for filtering modules
 */
export type DomainMode = 'all' | 'breeding' | 'operations' | 'research' | 'admin';

/**
 * A navigation item within a section
 */
export interface DivisionNavItem {
  id: string;
  name: string;
  route: string;
  icon?: string;
  isAbsolute?: boolean;
  requiredDataScopes?: string[];
}

/**
 * A section within a division (for sub-navigation)
 * Can contain either direct items or nested subgroups
 */
export interface DivisionSection {
  id: string;
  name: string;
  route: string;
  icon?: string;
  description?: string;
  /** If true, route is absolute (e.g., '/programs'), otherwise relative to division route */
  isAbsolute?: boolean;
  requiredDataScopes?: string[];
  /** Nested items within this section (for subgrouping) */
  items?: DivisionNavItem[];
  /** Domains this section belongs to */
  domains?: DomainMode[];
}

/**
 * Division definition - the core unit of the Parashakti framework
 */
export interface Division {
  // Identity
  id: string;
  name: string;
  description: string;
  icon: string;
  
  // Routing
  route: string;
  component?: LazyExoticComponent<ComponentType<unknown>> | ComponentType<unknown>;
  
  // Access Control
  requiredPermissions: string[];
  requiredDataScopes?: string[];
  featureFlag?: string;
  
  // Metadata
  status: DivisionStatus;
  version: string;
  
  // Domains (for filtering)
  domains?: DomainMode[];

  // Sub-navigation
  sections?: DivisionSection[];

  // Flatten: render pages directly under division (no section level) for small divisions
  flatten?: boolean;
  
  // Dependencies on other divisions
  dependencies?: string[];
}

/**
 * Division registry state
 */
export interface DivisionRegistryState {
  divisions: Division[];
  activeDivisionId: string | null;
  
  // Actions
  getDivision: (id: string) => Division | undefined;
  getActiveDivisions: () => Division[];
  setActiveDivision: (id: string) => void;
  isDivisionEnabled: (id: string) => boolean;
}

// --- Workspace registry types (moved from global types per CAPABILITY_HIERARCHY.md) ---

export type WorkspaceId = string;
export type ModuleId = string;

export interface Workspace {
  id: WorkspaceId;
  name: string;
  description: string;
  longDescription?: string;
  icon: string;
  color: string;
  bgColor: string;
  landingRoute: string;
  modules: string[];
  targetUsers: string[];
  pageCount: number;
  isBrAPIAligned: boolean;
  pages?: { id: string; name: string; route: string; isCrossAccess?: boolean; crossAccessWorkspaces?: string[] }[];
  route?: string;
}

export interface WorkspaceModule {
  id: string;
  name: string;
  description: string;
  icon: string;
  route: string;
  isBrAPI: boolean;
  workspaces: string[];
  pages: { id: string; name: string; route: string; isCrossAccess?: boolean; crossAccessWorkspaces?: string[] }[];
}

export interface CrossAccessConfig {
  route: string;
  primaryWorkspace: WorkspaceId;
  additionalWorkspaces: WorkspaceId[];
}

export interface WorkspacePreferences {
  defaultWorkspace: string | null;
  recentWorkspaces: string[];
  showGatewayOnLogin: boolean;
  lastWorkspace: string | null;
  lastChanged: string | null;
}
