/**
 * Tests for navigation-derived.ts
 * 
 * These tests verify that the derived surface generators work correctly
 * with the navigation tree.
 */

import { describe, it, expect } from 'vitest';
import {
  generateRoutesFromNavigation,
  generateSidebarFromNavigation,
  generateSidebarForDivision,
  generateCommandsFromNavigation,
  searchCommands,
  generateBreadcrumbsFromNavigation,
  findNavigationNodeByPath,
  findNavigationNodeById,
  getAllNavigationPaths,
  derivedRoutes,
  derivedSidebar,
  derivedCommands,
} from '../navigation-derived';
import { navigationTree } from '../navigation-source';
import { workspaceModules } from '../workspaces';

describe('generateRoutesFromNavigation', () => {
  it('should generate routes from navigation tree', () => {
    const routes = generateRoutesFromNavigation();
    expect(routes.length).toBeGreaterThan(0);
  });

  it('should include division metadata in routes', () => {
    const routes = generateRoutesFromNavigation();
    const breeding = routes.find(r => r.id === 'breeding');
    expect(breeding).toBeDefined();
    expect(breeding?.divisionId).toBe('breeding');
  });

  it('should include child routes', () => {
    const routes = generateRoutesFromNavigation();
    const breeding = routes.find(r => r.id === 'breeding');
    expect(breeding).toBeDefined();
    expect(breeding?.path).toBe('/programs');
  });
});

describe('generateSidebarFromNavigation', () => {
  it('should generate sidebar menu from navigation tree', () => {
    const sidebar = generateSidebarFromNavigation();
    expect(sidebar.length).toBeGreaterThan(0);
  });

  it('should preserve hierarchy in sidebar', () => {
    const sidebar = generateSidebarFromNavigation();
    const breeding = sidebar.find(s => s.id === 'breeding');
    expect(breeding).toBeDefined();
    expect(breeding?.children).toBeDefined();
    expect(breeding?.children?.length).toBeGreaterThan(0);
  });

  it('should filter by division when specified', () => {
    const sidebar = generateSidebarFromNavigation(navigationTree, {
      divisionId: 'breeding',
    });
    expect(sidebar.every(s => s.divisionId === 'breeding')).toBe(true);
  });

  it('should respect maxDepth option', () => {
    const sidebar = generateSidebarFromNavigation(navigationTree, {
      maxDepth: 1,
    });
    // At depth 1, children should be empty array (depth 2 is beyond maxDepth)
    expect(sidebar[0]?.children).toEqual([]);
  });
});

describe('generateSidebarForDivision', () => {
  it('should return sidebar items for a specific division', () => {
    const sidebar = generateSidebarForDivision('breeding');
    expect(sidebar.length).toBeGreaterThan(0);
  });

  it('should return empty array for non-existent division', () => {
    const sidebar = generateSidebarForDivision('non-existent');
    expect(sidebar).toEqual([]);
  });
});

describe('generateCommandsFromNavigation', () => {
  it('should generate command palette items from navigation tree', () => {
    const commands = generateCommandsFromNavigation();
    expect(commands.length).toBeGreaterThan(0);
  });

  it('should include keywords for search', () => {
    const commands = generateCommandsFromNavigation();
    const breeding = commands.find(c => c.id === 'breeding');
    expect(breeding?.keywords).toBeDefined();
    expect(breeding?.keywords?.length).toBeGreaterThan(0);
  });

  it('should build subtitle from parent context', () => {
    const commands = generateCommandsFromNavigation();
    // Find a nested item
    const ldAnalysis = commands.find(c => c.id === 'linkage-disequilibrium');
    expect(ldAnalysis).toBeDefined();
    expect(ldAnalysis?.subtitle).toContain('Genomics');
  });
});

describe('searchCommands', () => {
  it('should filter commands by query', () => {
    const results = searchCommands('genomics');
    expect(results.length).toBeGreaterThan(0);
    // Results should match the query in title, subtitle, or keywords
    const allMatch = results.every(c => {
      const searchText = [
        c.title,
        c.subtitle,
        ...(c.keywords || []),
      ].filter(Boolean).join(' ').toLowerCase();
      return searchText.includes('genomics');
    });
    expect(allMatch).toBe(true);
  });

  it('should return all commands for empty query', () => {
    const allCommands = generateCommandsFromNavigation();
    const results = searchCommands('');
    expect(results.length).toBe(allCommands.length);
  });
});

describe('generateBreadcrumbsFromNavigation', () => {
  it('should generate breadcrumbs for a valid path', () => {
    const breadcrumbs = generateBreadcrumbsFromNavigation('/programs');
    expect(breadcrumbs.length).toBeGreaterThan(0);
    expect(breadcrumbs[breadcrumbs.length - 1]?.path).toBe('/programs');
  });

  it('should return empty array for non-existent path', () => {
    const breadcrumbs = generateBreadcrumbsFromNavigation('/non-existent-path');
    expect(breadcrumbs).toEqual([]);
  });

  it('should build path from root to target', () => {
    const breadcrumbs = generateBreadcrumbsFromNavigation('/linkage-disequilibrium');
    expect(breadcrumbs.length).toBeGreaterThan(1);
    // First item should be a division
    expect(breadcrumbs[0]?.id).toBe('genomics');
  });
});

describe('findNavigationNodeByPath', () => {
  it('should find node by path', () => {
    const node = findNavigationNodeByPath('/programs');
    expect(node).toBeDefined();
    expect(node?.divisionId).toBe('breeding');
  });

  it('should return undefined for non-existent path', () => {
    const node = findNavigationNodeByPath('/non-existent');
    expect(node).toBeUndefined();
  });

  it('resolves deep links to the nearest owning navigation item', () => {
    const tree = [{
      id: 'seed-bank',
      label: 'Seed Bank',
      path: '/seed-bank',
      divisionId: 'seed-bank',
      children: [{
        id: 'accessions',
        label: 'Accessions',
        path: '/seed-bank/accessions',
        divisionId: 'seed-bank',
        children: [{
          id: 'accession-list',
          label: 'Accession List',
          path: '/seed-bank/accessions',
          divisionId: 'seed-bank',
        }],
      }],
    }];

    const node = findNavigationNodeByPath('/seed-bank/accessions/ACC-1?tab=passport', tree);

    expect(node?.id).toBe('accession-list');
    expect(findNavigationNodeByPath('/seed-bankish', tree)).toBeUndefined();
  });

  it('assigns deep routes to the longest slash-bounded navigation path', () => {
    const tree = [{
      id: 'division',
      label: 'Division',
      path: '/catalog',
      divisionId: 'catalog',
      children: [{
        id: 'section',
        label: 'Section',
        path: '/catalog/accessions',
        divisionId: 'catalog',
        children: [{
          id: 'page',
          label: 'Page',
          path: '/catalog/accessions/recent',
          divisionId: 'catalog',
        }],
      }],
    }];

    expect(findNavigationNodeByPath('/catalog/accessions/recent/ACC-1', tree)?.id).toBe('page');
    expect(findNavigationNodeByPath('/catalog/accessions/recently', tree)?.id).toBe('section');
  });
});

describe('findNavigationNodeById', () => {
  it('should find node by ID', () => {
    const node = findNavigationNodeById('breeding');
    expect(node).toBeDefined();
    expect(node?.label).toBe('Breeding');
  });

  it('should return undefined for non-existent ID', () => {
    const node = findNavigationNodeById('non-existent');
    expect(node).toBeUndefined();
  });
});

describe('getAllNavigationPaths', () => {
  it('should return all paths from navigation tree', () => {
    const paths = getAllNavigationPaths();
    expect(paths.length).toBeGreaterThan(0);
    expect(paths).toContain('/programs');
    expect(paths).toContain('/seed-operations/dashboard');
    expect(paths).toContain('/seed-bank/lots');
    expect(paths).not.toContain('/seed-operations/lots');
    expect(paths).not.toContain('/seedlots');
    expect(derivedCommands.filter(command => command.route === '/seed-bank/lots')).toMatchObject([
      { title: 'Research Seed Lots', divisionId: 'seed-bank' },
    ]);
  });

  it('keeps the general dashboard global without assigning it to Seed Operations', () => {
    const global = workspaceModules.find(module => module.id === 'global');
    expect(global?.pages.map(page => page.route)).toContain('/dashboard');
    expect(derivedRoutes.filter(route => route.divisionId === 'seed-operations').map(route => route.path))
      .not.toContain('/dashboard');
  });
});

describe('Pre-generated exports', () => {
  it('should export derivedRoutes', () => {
    expect(derivedRoutes.length).toBeGreaterThan(0);
  });

  it('should export derivedSidebar', () => {
    expect(derivedSidebar.length).toBeGreaterThan(0);
  });

  it('should export derivedCommands', () => {
    expect(derivedCommands.length).toBeGreaterThan(0);
  });
});
