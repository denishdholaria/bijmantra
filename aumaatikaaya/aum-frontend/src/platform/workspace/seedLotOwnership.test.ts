import { describe, expect, it } from 'vitest'
import { seedBankManifest } from '@/capabilities/seed-bank'
import { seedOperationsManifest } from '@/capabilities/seed-operations'
import { getDivision, getNavigableDivisions } from './divisions'
import {
  getPrimaryWorkspaceForRoute, getWorkspace, getWorkspaceRoutes, isRouteInWorkspace, workspaceModules,
} from './workspaces'

const lots = '/seed-bank/lots'
const dashboard = '/seed-operations/dashboard'
const oldOrLegacy = /^\/(?:seedlots|seed-operations\/lots|inventory|seed-bank\/inventory)(?:\/|$)/

describe('research and commercial navigation ownership', () => {
  it('places one Research Seed Lots destination beside accessions in Seed Bank', () => {
    const destinations = getNavigableDivisions().flatMap(division => (division.sections ?? []).flatMap(section =>
      (section.items?.length ? section.items : [section]).map(item => ({
        division: division.id, section: section.id, route: item.route, name: item.name,
      }))))
    expect(destinations.filter(item => item.route === lots || item.name === 'Research Seed Lots')).toEqual([
      { division: 'seed-bank', section: 'accessions', route: lots, name: 'Research Seed Lots' },
    ])
    expect(destinations.filter(item => oldOrLegacy.test(item.route))).toEqual([])
    expect(seedBankManifest.routes).toContain('/seed-bank/*')
    expect(seedBankManifest.description).toMatch(/research seed lots/i)
  })

  it('opens commercial operations at its dashboard and inventory at its warehouse', () => {
    expect(seedOperationsManifest.navigation.landingRoute).toBe(dashboard)
    expect(seedOperationsManifest.routes).toContain('/seed-operations/*')
    expect(seedOperationsManifest.routes.some(route => oldOrLegacy.test(route))).toBe(false)
    expect(getDivision('seed-operations')?.route).toBe(dashboard)
    expect(getDivision('seed-operations')?.sections?.find(section => section.id === 'overview')?.route).toBe(dashboard)
    expect(getWorkspace('seed-ops')?.landingRoute).toBe(dashboard)
    expect(workspaceModules.find(module => module.id === 'inventory')?.route).toBe('/seed-operations/warehouse')
  })

  it('keeps research pages out of breeding and commercial workspace ownership', () => {
    expect(getWorkspace('genebank')?.landingRoute).toBe('/seed-bank/dashboard')
    expect(workspaceModules.flatMap(module => module.pages.filter(page => page.route === lots)
      .map(page => [module.id, page.name]))).toEqual([['seed-bank', 'Research Seed Lots']])
    for (const route of [lots, lots + '/new', lots + '/one']) {
      expect(getPrimaryWorkspaceForRoute(route)).toBe('genebank')
      expect(isRouteInWorkspace(route, 'seed-ops')).toBe(false)
      expect(isRouteInWorkspace(route, 'breeding')).toBe(false)
    }
    for (const workspace of ['seed-ops', 'breeding', 'genebank'] as const) {
      expect(getWorkspaceRoutes(workspace).filter(route => oldOrLegacy.test(route))).toEqual([])
    }
  })
})
